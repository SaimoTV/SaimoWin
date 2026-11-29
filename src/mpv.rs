//! Player de vídeo: o mpv, carregado da DLL que vai junto no pacote.
//!
//! A imagem não vai para uma janela do mpv: ele desenha dentro do mesmo
//! framebuffer OpenGL da interface (API de render do libmpv), e a lista de
//! canais é desenhada por cima. Sem isso seriam duas janelas disputando a tela.
//!
//! As funções são resolvidas em tempo de execução (`libloading`), então não é
//! preciso biblioteca de importação do mpv para compilar do Mac para o Windows.

use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

#[allow(non_camel_case_types)]
type mpv_handle = c_void;
#[allow(non_camel_case_types)]
type mpv_render_context = c_void;

static HWDEC: std::sync::OnceLock<&'static str> = std::sync::OnceLock::new();

/// Decodificação por hardware que o mpv vai pedir. Dita pela placa (ver `main.rs`) e, depois de uma
/// queda, pelo modo seguro: nenhuma, decodificando no processador.
pub fn preferir_hwdec(valor: &'static str) {
    let _ = HWDEC.set(valor);
}

/// O que será pedido ao mpv, para o registro de abertura.
pub fn hwdec_pedido() -> &'static str {
    hwdec_escolhido()
}

fn hwdec_escolhido() -> &'static str {
    if crate::diagnostico::nivel() >= 1 {
        return "no";
    }
    HWDEC.get().copied().unwrap_or("auto-copy-safe")
}

#[repr(C)]
struct MpvRenderParam {
    tipo: c_int,
    dados: *mut c_void,
}

#[repr(C)]
struct MpvOpenGLInitParams {
    get_proc_address: extern "C" fn(*mut c_void, *const c_char) -> *mut c_void,
    get_proc_address_ctx: *mut c_void,
    /// Só existe na libmpv 1.x (mpv 0.34 e anteriores, a do AppImage do Linux),
    /// que lê este campo como texto: sem ele, lia lixo e caía. A 2.x o ignora.
    extra_exts: *const c_char,
}

#[repr(C)]
struct MpvOpenGLFbo {
    fbo: c_int,
    w: c_int,
    h: c_int,
    internal_format: c_int,
}

#[repr(C)]
struct MpvEvent {
    event_id: c_int,
    error: c_int,
    reply_userdata: u64,
    data: *mut c_void,
}

#[repr(C)]
struct MpvEventEndFile {
    reason: c_int,
    error: c_int,
    /// Qual item da playlist acabou (libmpv 0.33+).
    playlist_entry_id: i64,
}

#[repr(C)]
struct MpvEventStartFile {
    playlist_entry_id: i64,
}

const PARAM_INVALID: c_int = 0;
const PARAM_API_TYPE: c_int = 1;
const PARAM_OPENGL_INIT_PARAMS: c_int = 2;
const PARAM_OPENGL_FBO: c_int = 3;
const PARAM_FLIP_Y: c_int = 4;

const EVENT_SHUTDOWN: c_int = 1;
const EVENT_START_FILE: c_int = 6;
const EVENT_END_FILE: c_int = 7;
const EVENT_FILE_LOADED: c_int = 8;
const EVENT_PLAYBACK_RESTART: c_int = 21;
const END_FILE_EOF: c_int = 0;
const END_FILE_ERROR: c_int = 4;

/// O que a tela precisa saber do player, sem falar C.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Aviso {
    /// O arquivo abriu e o vídeo começou.
    Tocando,
    /// A fonte morreu: hora de tentar a próxima.
    Falhou,
    /// Acabou sozinho (VOD) ou o servidor cortou.
    Fim,
}

/// Decide o que um fim de arquivo significa.
///
/// O `loadfile replace` encerra o arquivo anterior com motivo STOP, e esse
/// aviso chega depois que a fonte nova já começou. Tratado como "fim", ele
/// derrubava a fonte nova, que derrubava a seguinte — e o canal passava por
/// todas as fontes em um segundo e dizia que estava fora do ar. Agora só conta
/// o fim do arquivo que está de fato no ar, e só por erro ou fim de verdade.
#[derive(Default)]
pub struct Vigia {
    atual: Option<i64>,
}

impl Vigia {
    pub fn comecou(&mut self, item: i64) {
        self.atual = Some(item);
    }

    pub fn acabou(&mut self, item: i64, motivo: c_int) -> Option<Aviso> {
        // Fim de um arquivo que já foi substituído: aviso atrasado, ignora.
        if self.atual.is_some_and(|a| a != item) {
            return None;
        }
        match motivo {
            END_FILE_ERROR => Some(Aviso::Falhou),
            END_FILE_EOF => Some(Aviso::Fim),
            // STOP, QUIT e REDIRECT: foi o próprio app que trocou ou parou.
            _ => None,
        }
    }
}

struct Simbolos {
    _lib: libloading::Library,
    create: unsafe extern "C" fn() -> *mut mpv_handle,
    initialize: unsafe extern "C" fn(*mut mpv_handle) -> c_int,
    set_option_string: unsafe extern "C" fn(*mut mpv_handle, *const c_char, *const c_char) -> c_int,
    set_property_string: unsafe extern "C" fn(*mut mpv_handle, *const c_char, *const c_char) -> c_int,
    get_property_string: unsafe extern "C" fn(*mut mpv_handle, *const c_char) -> *mut c_char,
    free: unsafe extern "C" fn(*mut c_void),
    command: unsafe extern "C" fn(*mut mpv_handle, *const *const c_char) -> c_int,
    wait_event: unsafe extern "C" fn(*mut mpv_handle, f64) -> *mut MpvEvent,
    wakeup: unsafe extern "C" fn(*mut mpv_handle),
    terminate_destroy: unsafe extern "C" fn(*mut mpv_handle),
    render_context_create:
        unsafe extern "C" fn(*mut *mut mpv_render_context, *mut mpv_handle, *mut MpvRenderParam) -> c_int,
    render_context_render: unsafe extern "C" fn(*mut mpv_render_context, *mut MpvRenderParam) -> c_int,
    render_context_free: unsafe extern "C" fn(*mut mpv_render_context),
}

/// Ponteiro do mpv atravessando threads: a API do libmpv é feita para isso.
struct Ponteiro(*mut mpv_handle);
unsafe impl Send for Ponteiro {}
unsafe impl Sync for Ponteiro {}

struct Render(*mut mpv_render_context);
unsafe impl Send for Render {}
unsafe impl Sync for Render {}

/// O número de cada mpv do app: o Saimo Connect usa para saber que lista
/// cada um está tocando.
static PROXIMO_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

pub struct Mpv {
    id: u64,
    simbolos: Arc<Simbolos>,
    handle: Arc<Ponteiro>,
    render: Mutex<Option<Render>>,
    erro_render: Mutex<Option<String>>,
    avisos: Receiver<Aviso>,
    _emissor: Sender<Aviso>,
    /// Pede à thread dos avisos que pare, antes de o handle ser destruído.
    parar_avisos: Arc<std::sync::atomic::AtomicBool>,
    thread_avisos: Mutex<Option<std::thread::JoinHandle<()>>>,
    /// O `loadfile` ganhou o argumento `index` no mpv 0.38; a libmpv 0.34 do
    /// AppImage do Linux lê esse lugar como as opções e recusa o comando.
    loadfile_com_indice: bool,
}

/// "mpv 0.34.1", "mpv v0.40.0-dirty" -> (0, 34). Sem número, supõe recente.
fn versao_do_mpv(texto: &str) -> (u32, u32) {
    let numeros: Vec<u32> = texto
        .split(|c: char| !c.is_ascii_digit())
        .filter(|p| !p.is_empty())
        .take(2)
        .filter_map(|p| p.parse().ok())
        .collect();
    match numeros[..] {
        [a, b] => (a, b),
        _ => (99, 0),
    }
}

#[derive(Debug, Clone)]
pub struct Faixa {
    pub id: String,
    pub titulo: String,
    pub selecionada: bool,
}

// Ponteiros só são tocados por estes métodos, todos sincronizados pelo próprio
// libmpv, que é thread-safe.
unsafe impl Send for Mpv {}
unsafe impl Sync for Mpv {}

/// Endereço das funções de OpenGL, que no Windows moram em dois lugares: as do
/// OpenGL 1.1 na opengl32.dll e o resto no driver, via wglGetProcAddress.
extern "C" fn endereco_gl(_ctx: *mut c_void, nome: *const c_char) -> *mut c_void {
    #[cfg(windows)]
    unsafe {
        extern "system" {
            fn wglGetProcAddress(name: *const c_char) -> *mut c_void;
            fn LoadLibraryA(name: *const c_char) -> *mut c_void;
            fn GetProcAddress(modulo: *mut c_void, name: *const c_char) -> *mut c_void;
        }
        // O wglGetProcAddress não devolve só nulo quando não acha: a própria
        // documentação da Microsoft lista 1, 2, 3 e -1 como valores de falha.
        // O -1 passava pela conferência antiga e ia para o mpv como endereço
        // bom — e o mpv o chamava. Toda função do OpenGL 1.1 (glClear,
        // glViewport, glGetString) cai nesse caso em boa parte dos drivers.
        let falhou = |p: *mut c_void| {
            let valor = p as usize;
            p.is_null() || valor <= 3 || valor == usize::MAX
        };
        let achado = wglGetProcAddress(nome);
        if !falhou(achado) {
            return achado;
        }
        // LoadLibraryA e não GetModuleHandleA: se a opengl32 ainda não estiver
        // carregada no processo, o handle viria nulo e ficaria sem nada.
        let opengl32 = LoadLibraryA(b"opengl32.dll\0".as_ptr() as *const c_char);
        if opengl32.is_null() {
            return std::ptr::null_mut();
        }
        GetProcAddress(opengl32, nome)
    }
    // Fora do Windows o endereço sai do próprio processo: o OpenGL já está
    // carregado pela janela, e é assim que dá para rodar este mesmo caminho
    // aqui no Mac para conferir o desenho sem depender de uma máquina Windows.
    #[cfg(target_os = "linux")]
    unsafe {
        endereco_gl_linux(nome)
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    unsafe {
        extern "C" {
            fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
        }
        const RTLD_DEFAULT: *mut c_void = std::ptr::null_mut();
        dlsym(RTLD_DEFAULT, nome)
    }
}

/// No Linux a janela abre o contexto pelo EGL (Wayland e a maioria dos X11) ou
/// pelo GLX, e as duas bibliotecas são carregadas por ela com escopo local: o
/// dlsym global não as enxerga. Pergunta a quem é dono do contexto atual.
#[cfg(target_os = "linux")]
unsafe fn endereco_gl_linux(nome: *const c_char) -> *mut c_void {
    use std::sync::OnceLock;
    type Pegar = unsafe extern "C" fn(*const c_char) -> *mut c_void;
    type Atual = unsafe extern "C" fn() -> *mut c_void;
    struct Gl {
        _egl: Option<libloading::Library>,
        _glx: Option<libloading::Library>,
        egl_atual: Option<Atual>,
        egl_pegar: Option<Pegar>,
        glx_pegar: Option<Pegar>,
    }
    unsafe impl Send for Gl {}
    unsafe impl Sync for Gl {}
    static GL: OnceLock<Gl> = OnceLock::new();
    let gl = GL.get_or_init(|| {
        let abrir = |nomes: &[&str]| nomes.iter().find_map(|n| libloading::Library::new(*n).ok());
        let egl = abrir(&["libEGL.so.1", "libEGL.so"]);
        let glx = abrir(&["libGLX.so.0", "libGL.so.1", "libGL.so"]);
        let simbolo = |lib: &Option<libloading::Library>, s: &[u8]| -> Option<*mut c_void> {
            lib.as_ref().and_then(|l| l.get::<*mut c_void>(s).ok().map(|p| *p))
        };
        let egl_atual = simbolo(&egl, b"eglGetCurrentContext\0").map(|p| std::mem::transmute::<_, Atual>(p));
        let egl_pegar = simbolo(&egl, b"eglGetProcAddress\0").map(|p| std::mem::transmute::<_, Pegar>(p));
        let glx_pegar = simbolo(&glx, b"glXGetProcAddressARB\0")
            .or_else(|| simbolo(&glx, b"glXGetProcAddress\0"))
            .map(|p| std::mem::transmute::<_, Pegar>(p));
        Gl { _egl: egl, _glx: glx, egl_atual, egl_pegar, glx_pegar }
    });
    let contexto_egl = gl.egl_atual.map(|f| !f().is_null()).unwrap_or(false);
    let achado = match (contexto_egl, gl.egl_pegar, gl.glx_pegar) {
        (true, Some(egl), _) => egl(nome),
        (_, _, Some(glx)) => glx(nome),
        (_, Some(egl), None) => egl(nome),
        _ => std::ptr::null_mut(),
    };
    if !achado.is_null() {
        return achado;
    }
    extern "C" {
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    }
    dlsym(std::ptr::null_mut(), nome)
}

impl Mpv {
    /// Carrega a DLL ao lado do executável e sobe um mpv sem janela própria.
    pub fn novo(caminho_da_dll: &std::path::Path) -> Result<Self, String> {
        let simbolos = unsafe {
            let lib = libloading::Library::new(caminho_da_dll)
                .map_err(|e| format!("não achei o mpv ({}): {e}", caminho_da_dll.display()))?;
            macro_rules! pega {
                ($nome:literal) => {
                    *lib.get(concat!($nome, "\0").as_bytes())
                        .map_err(|e| format!("mpv sem {}: {e}", $nome))?
                };
            }
            Simbolos {
                create: pega!("mpv_create"),
                initialize: pega!("mpv_initialize"),
                set_option_string: pega!("mpv_set_option_string"),
                set_property_string: pega!("mpv_set_property_string"),
                get_property_string: pega!("mpv_get_property_string"),
                free: pega!("mpv_free"),
                command: pega!("mpv_command"),
                wait_event: pega!("mpv_wait_event"),
                wakeup: pega!("mpv_wakeup"),
                terminate_destroy: pega!("mpv_terminate_destroy"),
                render_context_create: pega!("mpv_render_context_create"),
                render_context_render: pega!("mpv_render_context_render"),
                render_context_free: pega!("mpv_render_context_free"),
                _lib: lib,
            }
        };
        let simbolos = Arc::new(simbolos);

        let handle = unsafe { (simbolos.create)() };
        if handle.is_null() {
            return Err("mpv_create falhou".into());
        }

        let opcoes = [
            // Sem janela própria: quem desenha é a API de render.
            ("vo", "libmpv"),
            // A API de render usa OpenGL/WGL. No Windows, decodificação
            // direta por D3D11 exige ANGLE; alguns drivers aceitam a faixa mas
            // entregam somente quadros pretos. O modo copy continua usando a
            // GPU para decodificar e traz o quadro para a memória antes de
            // desenhá-lo. Só a lista segura do mpv: forçar D3D11VA/NVDEC em
            // todos os codecs (2.3.0) fechava o app em notebooks com placa
            // dedicada, e só parava abrindo pela placa integrada.
            ("hwdec", hwdec_escolhido()),
            // Ao vivo: perder quadro é melhor que atrasar a imagem.
            ("profile", "low-latency"),
            ("cache", "yes"),
            ("demuxer-max-bytes", "64MiB"),
            ("network-timeout", "20"),
            ("user-agent", crate::AGENTE),
            // Há origem que recusa quem não manda "Accept": o EmbedPlayer, dos
            // doramas e animes novos, responde 200 com "security error" no
            // lugar da playlist.
            ("http-header-fields", "Accept: */*"),
            // O EmbedPlayer serve os pedaços do HLS com extensão ".js", e o
            // FFmpeg os recusa por isso: "not in allowed_segment_extensions".
            // Sem estas duas opções a duração do filme sai vazia — e é dela
            // que depende guardar onde a pessoa parou.
            ("demuxer-lavf-o-add", "allowed_segment_extensions=ALL"),
            ("demuxer-lavf-o-add", "extension_picky=0"),
            ("tls-verify", "no"),
            ("keep-open", "no"),
            ("idle", "yes"),
            ("osc", "no"),
            ("input-default-bindings", "no"),
            ("terminal", "no"),
            // O quadro de "tocando agora" do Windows é do app (`midia.rs`),
            // com a logo e o nome do canal; o do mpv só saberia o endereço.
            ("media-controls", "no"),
        ];
        // Para suporte: SAIMO_MPV_LOG=arquivo grava o log do próprio mpv.
        let log_do_mpv = std::env::var("SAIMO_MPV_LOG").ok();
        let opcoes = opcoes.into_iter().chain(log_do_mpv.as_deref().map(|a| ("log-file", a)));
        for (nome, valor) in opcoes {
            let n = CString::new(nome).unwrap();
            let v = CString::new(valor).unwrap();
            unsafe { (simbolos.set_option_string)(handle, n.as_ptr(), v.as_ptr()) };
        }
        if unsafe { (simbolos.initialize)(handle) } < 0 {
            return Err("mpv_initialize falhou".into());
        }

        let handle = Arc::new(Ponteiro(handle));
        let (emissor, avisos) = channel();

        // Thread só para os avisos do mpv: sem ela, uma fonte morta não teria
        // como avisar a tela para pular para a próxima.
        let parar_avisos = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let thread_avisos = {
            let simbolos = simbolos.clone();
            let handle = handle.clone();
            let emissor = emissor.clone();
            let parar = parar_avisos.clone();
            std::thread::spawn(move || {
                let mut vigia = Vigia::default();
                loop {
                // O handle pode estar sendo destruído (fim da abertura, troca de tela): parar
                // ANTES de chamar o mpv de novo. Chamar mpv_wait_event num handle já destruído
                // corrompia a memória do processo e derrubava o app (queda no talloc do libmpv
                // e no heap do ntdll) poucos segundos depois de abrir, em alguns PCs.
                if parar.load(std::sync::atomic::Ordering::SeqCst) {
                    return;
                }
                let evento = unsafe { (simbolos.wait_event)(handle.0, 1.0) };
                if evento.is_null() {
                    continue;
                }
                let evento = unsafe { &*evento };
                if evento.event_id == EVENT_SHUTDOWN || parar.load(std::sync::atomic::Ordering::SeqCst) {
                    return;
                }
                let aviso = match evento.event_id {
                    EVENT_START_FILE if !evento.data.is_null() => {
                        let inicio = unsafe { &*(evento.data as *const MpvEventStartFile) };
                        vigia.comecou(inicio.playlist_entry_id);
                        None
                    }
                    EVENT_END_FILE if !evento.data.is_null() => {
                        let fim = unsafe { &*(evento.data as *const MpvEventEndFile) };
                        vigia.acabou(fim.playlist_entry_id, fim.reason)
                    }
                    EVENT_FILE_LOADED | EVENT_PLAYBACK_RESTART => Some(Aviso::Tocando),
                    _ => None,
                };
                if let Some(aviso) = aviso {
                    if emissor.send(aviso).is_err() {
                        return;
                    }
                }
                }
            })
        };

        let versao = unsafe {
            let nome = CString::new("mpv-version").unwrap();
            let bruto = (simbolos.get_property_string)(handle.0, nome.as_ptr());
            if bruto.is_null() {
                (99, 0)
            } else {
                let texto = std::ffi::CStr::from_ptr(bruto).to_string_lossy().into_owned();
                (simbolos.free)(bruto as *mut c_void);
                versao_do_mpv(&texto)
            }
        };
        Ok(Mpv {
            loadfile_com_indice: versao >= (0, 38),
            id: PROXIMO_ID.fetch_add(1, std::sync::atomic::Ordering::SeqCst),
            simbolos,
            handle,
            render: Mutex::new(None),
            erro_render: Mutex::new(None),
            avisos,
            _emissor: emissor,
            parar_avisos,
            thread_avisos: Mutex::new(Some(thread_avisos)),
        })
    }

    /// Liga o mpv ao contexto OpenGL da janela. Só pode ser chamado na thread
    /// que desenha.
    pub fn ligar_video(&self) -> Result<(), String> {
        let mut render = self.render.lock().unwrap();
        if render.is_some() {
            return Ok(());
        }
        let mut init = MpvOpenGLInitParams {
            get_proc_address: endereco_gl,
            get_proc_address_ctx: std::ptr::null_mut(),
            extra_exts: std::ptr::null(),
        };
        let api = CString::new("opengl").unwrap();
        let mut params = [
            MpvRenderParam { tipo: PARAM_API_TYPE, dados: api.as_ptr() as *mut c_void },
            MpvRenderParam {
                tipo: PARAM_OPENGL_INIT_PARAMS,
                dados: &mut init as *mut _ as *mut c_void,
            },
            MpvRenderParam { tipo: PARAM_INVALID, dados: std::ptr::null_mut() },
        ];
        let mut contexto: *mut mpv_render_context = std::ptr::null_mut();
        let erro = unsafe {
            (self.simbolos.render_context_create)(&mut contexto, self.handle.0, params.as_mut_ptr())
        };
        if erro < 0 || contexto.is_null() {
            let mensagem = format!("mpv_render_context_create falhou ({erro})");
            *self.erro_render.lock().unwrap() = Some(mensagem.clone());
            return Err(mensagem);
        }
        *self.erro_render.lock().unwrap() = None;
        *render = Some(Render(contexto));
        Ok(())
    }

    pub fn erro_de_video(&self) -> Option<String> {
        self.erro_render.lock().unwrap().clone()
    }

    /// Desenha o quadro atual no framebuffer que já está ligado.
    pub fn desenhar(&self, fbo: i32, largura: i32, altura: i32) {
        let render = self.render.lock().unwrap();
        let Some(contexto) = render.as_ref() else { return };
        let mut alvo = MpvOpenGLFbo { fbo, w: largura, h: altura, internal_format: 0 };
        // A imagem sai de cabeça para baixo sem isto: o OpenGL conta a altura
        // de baixo para cima, e o egui de cima para baixo.
        let mut inverter: c_int = 1;
        let mut params = [
            MpvRenderParam { tipo: PARAM_OPENGL_FBO, dados: &mut alvo as *mut _ as *mut c_void },
            MpvRenderParam { tipo: PARAM_FLIP_Y, dados: &mut inverter as *mut _ as *mut c_void },
            MpvRenderParam { tipo: PARAM_INVALID, dados: std::ptr::null_mut() },
        ];
        unsafe { (self.simbolos.render_context_render)(contexto.0, params.as_mut_ptr()) };
    }

    pub fn tocar(&self, url: &str, referer: Option<&str>, agente: Option<&str>) {
        crate::diagnostico::etapa("mpv: abrindo um título");
        self.tocar_com_legenda(url, referer, agente, None);
    }

    pub fn id(&self) -> u64 {
        self.id
    }

    /// Ao vivo: a lista passa pela régua do Saimo Connect (`connect::hls`),
    /// a mesma que o celular lê, para o som no celular tocar junto com a
    /// imagem daqui. Os pedaços continuam vindo direto da origem. Sem o
    /// Connect no ar, ou fora do HLS, toca direto como sempre.
    ///
    /// `rebase-start-time=no` só neste arquivo: a posição (`time-pos`) fica no
    /// carimbo de tempo dos próprios pedaços, que é como o app a leva para a
    /// régua comum.
    pub fn tocar_ao_vivo(&self, url: &str, referer: Option<&str>, agente: Option<&str>) {
        crate::diagnostico::etapa("mpv: abrindo um canal ao vivo");
        match crate::connect::pela_regua(url, referer, agente, self.id) {
            Some(local) => self.carregar(&local, url, referer, agente, None, &["rebase-start-time=no"], &[]),
            None => self.tocar(url, referer, agente),
        }
    }

    /// Como `tocar`, com uma legenda externa (arquivo .srt) já ligada à
    /// abertura. Trocar de fonte do mesmo título passa por aqui: a legenda
    /// escolhida acompanha, e não some junto com o arquivo anterior.
    pub fn tocar_com_legenda(&self, url: &str, referer: Option<&str>, agente: Option<&str>, legenda: Option<&str>) {
        self.carregar(url, url, referer, agente, legenda, &[], &[]);
    }

    /// Como `tocar_com_legenda`, encaminhando cabeçalhos HTTP extras vindos de
    /// `behaviorHints.proxyHeaders.request` de addons Stremio.
    pub fn tocar_com_opcoes(
        &self,
        url: &str,
        referer: Option<&str>,
        agente: Option<&str>,
        legenda: Option<&str>,
        cabecalhos: &[(String, String)],
    ) {
        self.carregar(url, url, referer, agente, legenda, &[], cabecalhos);
    }

    /// Abre `endereco`; `original` é o endereço da fonte (o mesmo, fora da
    /// régua), que decide as opções.
    fn carregar(
        &self,
        endereco: &str,
        original: &str,
        referer: Option<&str>,
        agente: Option<&str>,
        legenda: Option<&str>,
        extras: &[&str],
        cabecalhos: &[(String, String)],
    ) {
        let (ref_hdr, ua_hdr, campo_headers) = preparar_cabecalhos(cabecalhos);
        self.propriedade("referrer", referer.or(ref_hdr.as_deref()).unwrap_or(""));
        self.propriedade("user-agent", agente.or(ua_hdr.as_deref()).unwrap_or(crate::AGENTE));
        self.propriedade("http-header-fields", &campo_headers);
        // O atraso da legenda é do arquivo: o próximo recomeça no original.
        self.propriedade("sub-delay", "0");
        for (nome, valor) in crate::estilo_legenda::propriedades() {
            self.propriedade(nome, &valor);
        }
        let mut opcoes: Vec<String> = extras.iter().map(|o| o.to_string()).collect();
        // Alguns masters HLS são servidos como text/plain e terminam em .txt.
        // Sem a opção por arquivo o FFmpeg os detecta como terminal ANSI e o
        // MPV nunca chega às variantes, áudios ou legendas.
        if original.split('?').next().unwrap_or(original).to_ascii_lowercase().ends_with(".txt") {
            opcoes.push("demuxer-lavf-format=hls".to_string());
        }
        if let Some(caminho) = legenda {
            // %N%valor: o caminho pode ter vírgula ou dois-pontos (C:\...).
            opcoes.push(format!("sub-files=%{}%{}", caminho.len(), caminho));
        }
        if opcoes.is_empty() {
            self.comando(&["loadfile", endereco, "replace"]);
        } else {
            if self.loadfile_com_indice {
                self.comando(&["loadfile", endereco, "replace", "-1", &opcoes.join(",")]);
            } else {
                self.comando(&["loadfile", endereco, "replace", &opcoes.join(",")]);
            }
        }
    }

    /// Liga uma legenda externa ao que já está tocando e a seleciona.
    pub fn legenda_externa(&self, caminho: &str, titulo: &str, idioma: &str) {
        self.comando(&["sub-add", caminho, "select", titulo, idioma]);
    }

    /// Adianta (negativo) ou atrasa (positivo) a legenda, em segundos.
    pub fn atraso_da_legenda(&self, segundos: f64) {
        self.propriedade("sub-delay", &format!("{segundos:.2}"));
    }

    /// Filtro de áudio inteligente para deixar diálogos mais nítidos.
    pub fn voz_nitida(&self, ligado: bool) {
        let filtro = if ligado {
            "lavfi=[highpass=f=80,acompressor=threshold=-20dB:ratio=3:attack=15:release=150,loudnorm=I=-16:TP=-1.5:LRA=7]"
        } else {
            ""
        };
        self.propriedade("af", filtro);
    }

    /// Faixas que o MPV encontrou no master (variantes de vídeo, idiomas e
    /// legendas). Os nomes vêm do próprio manifesto quando existem.
    pub fn faixas(&self, tipo: &str) -> Vec<Faixa> {
        let total = self.ler("track-list/count").and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
        (0..total).filter_map(|i| {
            if self.ler(&format!("track-list/{i}/type")).as_deref() != Some(tipo) { return None; }
            let id = self.ler(&format!("track-list/{i}/id"))?;
            let idioma = self.ler(&format!("track-list/{i}/lang")).unwrap_or_default();
            let nome = self.ler(&format!("track-list/{i}/title")).unwrap_or_default();
            let altura = self.ler(&format!("track-list/{i}/demux-h"))
                .filter(|h| !h.is_empty() && h != "0")
                .or_else(|| self.ler("video-params/h").filter(|h| !h.is_empty() && h != "0"))
                .unwrap_or_default();
            let titulo = if tipo == "video" && !altura.is_empty() && altura != "0" {
                format!("{altura}p")
            } else if !nome.is_empty() && !idioma.is_empty() {
                format!("{nome} · {idioma}")
            } else if !nome.is_empty() {
                nome
            } else if !idioma.is_empty() {
                idioma
            } else {
                format!("Faixa {id}")
            };
            let selecionada = self.ler(&format!("track-list/{i}/selected")).as_deref() == Some("yes");
            Some(Faixa { id, titulo, selecionada })
        }).collect()
    }

    pub fn escolher_faixa(&self, tipo: &str, id: Option<&str>) {
        let propriedade = match tipo { "video" => "vid", "audio" => "aid", "sub" => "sid", _ => return };
        self.propriedade(propriedade, id.unwrap_or(if tipo == "sub" { "no" } else { "auto" }));
    }

    /// Pula para um ponto do arquivo (em segundos).
    pub fn ir_para(&self, segundos: f64) {
        self.comando(&["seek", &format!("{segundos:.0}"), "absolute"]);
    }

    /// Posição e duração do que está tocando, quando o mpv já sabe.
    /// Onde o vídeo está e quanto dura. Duração 0 quando a fonte não a diz —
    /// canal ao vivo, e também o HLS de origem que não declara o fim.
    pub fn posicao(&self) -> Option<(f64, f64)> {
        let posicao = self.ler("time-pos")?.parse::<f64>().ok()?;
        let duracao = self
            .ler("duration")
            .and_then(|d| d.parse::<f64>().ok())
            .filter(|d| *d > 0.0)
            .unwrap_or(0.0);
        Some((posicao, duracao))
    }

    /// Próximo (ou anterior) item da playlist carregada (as novelinhas).
    pub fn playlist_proximo(&self, frente: bool) {
        self.comando(&[if frente { "playlist-next" } else { "playlist-prev" }]);
    }

    pub fn parar(&self) {
        self.comando(&["stop"]);
    }

    pub fn pausa(&self, pausado: bool) {
        self.propriedade("pause", if pausado { "yes" } else { "no" });
    }

    pub fn volume(&self, valor: i32) {
        self.propriedade("volume", &valor.to_string());
    }

    pub fn mudo(&self, calado: bool) {
        self.propriedade("mute", if calado { "yes" } else { "no" });
    }

    /// Texto de uma propriedade do mpv, ou nada quando ela não existe agora.
    pub fn ler(&self, nome: &str) -> Option<String> {
        let n = CString::new(nome).ok()?;
        unsafe {
            let bruto = (self.simbolos.get_property_string)(self.handle.0, n.as_ptr());
            if bruto.is_null() {
                return None;
            }
            let texto = CStr::from_ptr(bruto).to_string_lossy().into_owned();
            (self.simbolos.free)(bruto as *mut c_void);
            Some(texto)
        }
    }

    pub fn avisos(&self) -> impl Iterator<Item = Aviso> + '_ {
        self.avisos.try_iter()
    }

    /// Qualquer propriedade do mpv ("speed", "panscan"…).
    pub fn definir(&self, nome: &str, valor: &str) {
        self.propriedade(nome, valor);
    }

    fn propriedade(&self, nome: &str, valor: &str) {
        let (Ok(n), Ok(v)) = (CString::new(nome), CString::new(valor)) else { return };
        unsafe { (self.simbolos.set_property_string)(self.handle.0, n.as_ptr(), v.as_ptr()) };
    }

    fn comando(&self, partes: &[&str]) {
        let textos: Vec<CString> = partes.iter().filter_map(|p| CString::new(*p).ok()).collect();
        let mut ponteiros: Vec<*const c_char> = textos.iter().map(|t| t.as_ptr()).collect();
        ponteiros.push(std::ptr::null());
        unsafe { (self.simbolos.command)(self.handle.0, ponteiros.as_ptr()) };
    }
}

impl Drop for Mpv {
    fn drop(&mut self) {
        crate::diagnostico::etapa("mpv: encerrando um player");
        // 1) A thread dos avisos sai do mpv_wait_event (o wakeup o devolve na hora) e termina;
        //    só então o handle pode ser destruído.
        self.parar_avisos.store(true, std::sync::atomic::Ordering::SeqCst);
        unsafe { (self.simbolos.wakeup)(self.handle.0) };
        if let Some(t) = self.thread_avisos.lock().ok().and_then(|mut g| g.take()) {
            let _ = t.join();
        }
        // 2) O contexto de vídeo antes do player (ordem exigida pelo libmpv).
        if let Some(render) = self.render.lock().unwrap().take() {
            unsafe { (self.simbolos.render_context_free)(render.0) };
        }
        // 3) O player.
        unsafe { (self.simbolos.terminate_destroy)(self.handle.0) };
        crate::diagnostico::etapa("mpv: player encerrado");
    }
}

/// Extrai `Referer` / `User-Agent` dos cabeçalhos extras (quando presentes)
/// e formata a lista restante no formato `http-header-fields` do libmpv.
pub fn preparar_cabecalhos(cabecalhos: &[(String, String)]) -> (Option<String>, Option<String>, String) {
    let mut referer = None;
    let mut agente = None;
    let mut tem_accept = false;
    let mut extras = Vec::new();
    for (chave, valor) in cabecalhos {
        let k = chave.trim();
        let v = valor.trim();
        if k.is_empty() || v.is_empty() {
            continue;
        }
        if k.eq_ignore_ascii_case("referer") || k.eq_ignore_ascii_case("referrer") {
            referer = Some(v.to_string());
        } else if k.eq_ignore_ascii_case("user-agent") {
            agente = Some(v.to_string());
        } else {
            if k.eq_ignore_ascii_case("accept") {
                tem_accept = true;
            }
            extras.push(format!("{k}: {v}"));
        }
    }
    if !tem_accept {
        extras.insert(0, "Accept: */*".to_string());
    }
    let formatado = extras
        .into_iter()
        .map(|campo| {
            if campo.contains(',') {
                format!("%{}%{}", campo.len(), campo)
            } else {
                campo
            }
        })
        .collect::<Vec<_>>()
        .join(",");
    (referer, agente, formatado)
}

#[cfg(test)]
mod testes {
    use super::*;

    const STOP: c_int = 2;
    const REDIRECT: c_int = 5;

    #[test]
    fn trocar_de_fonte_nao_derruba_a_nova() {
        // Canal A tocando (item 1); o app manda tocar B (item 2). O mpv avisa,
        // nesta ordem: B começou, A acabou por STOP.
        let mut v = Vigia::default();
        v.comecou(1);
        v.comecou(2);
        assert_eq!(v.acabou(1, STOP), None);
        // Mesmo um erro atrasado do arquivo antigo não conta.
        assert_eq!(v.acabou(1, END_FILE_ERROR), None);
    }

    #[test]
    fn stop_do_proprio_arquivo_nao_e_queda() {
        let mut v = Vigia::default();
        v.comecou(7);
        assert_eq!(v.acabou(7, STOP), None);
        assert_eq!(v.acabou(7, REDIRECT), None);
    }

    #[test]
    fn erro_e_fim_do_arquivo_no_ar_contam() {
        let mut v = Vigia::default();
        v.comecou(3);
        assert_eq!(v.acabou(3, END_FILE_ERROR), Some(Aviso::Falhou));
        assert_eq!(v.acabou(3, END_FILE_EOF), Some(Aviso::Fim));
    }

    #[test]
    fn rajada_de_trocas_so_ouve_a_ultima() {
        // Pular canais depressa: cinco loadfile seguidos.
        let mut v = Vigia::default();
        for item in 1..=5 {
            v.comecou(item);
        }
        for antigo in 1..5 {
            assert_eq!(v.acabou(antigo, STOP), None);
        }
        assert_eq!(v.acabou(5, END_FILE_ERROR), Some(Aviso::Falhou));
    }
}

#[cfg(test)]
mod testes_versao {
    use super::{preparar_cabecalhos, versao_do_mpv};

    #[test]
    fn le_a_versao_do_mpv() {
        assert_eq!(versao_do_mpv("mpv 0.34.1"), (0, 34));
        assert_eq!(versao_do_mpv("mpv v0.40.0-dirty"), (0, 40));
        assert_eq!(versao_do_mpv("mpv"), (99, 0));
        assert!(versao_do_mpv("mpv 0.38.0") >= (0, 38));
    }

    #[test]
    fn prepara_cabecalhos_para_mpv_preservando_accept_e_extraindo_referer_ua() {
        let (r0, u0, f0) = preparar_cabecalhos(&[]);
        assert_eq!((r0, u0), (None, None));
        assert_eq!(f0, "Accept: */*");

        let headers = vec![
            ("Referer".into(), "https://origem.exemplo/".into()),
            ("User-Agent".into(), "SaimoProxy/2.0".into()),
            ("Origin".into(), "https://origem.exemplo".into()),
        ];
        let (r1, u1, f1) = preparar_cabecalhos(&headers);
        assert_eq!(r1.as_deref(), Some("https://origem.exemplo/"));
        assert_eq!(u1.as_deref(), Some("SaimoProxy/2.0"));
        assert_eq!(f1, "Accept: */*,Origin: https://origem.exemplo");
    }
}
