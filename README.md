# Saimo TV para Windows e Linux

<p align="center">
  Saimo TV: <a href="https://github.com/SaimoTV/SaimoTV-Android">TV Box</a> · <a href="https://github.com/SaimoTV/Saimo-Cell-V2">Celular</a> · <b>Windows e Linux</b> · <a href="https://github.com/SaimoTV/SaimoPlayer">Mac e catálogo</a> · <a href="https://github.com/SaimoTV/Saimo-Site">Site</a> · <a href="https://github.com/SaimoTV">todos os apps</a>
</p>

Aplicativo nativo: janela, lista e letreiro desenhados pela GPU (egui sobre
OpenGL) e vídeo pelo mpv. Não há navegador nem página HTML em lugar nenhum.

Versão atual: **2.0.0**. O instalador sai no release único de
[SaimoPlayer](https://github.com/SaimoTV/saimo-downloads/releases/latest), e o
programa avisa quando há versão nova, lendo o `versao.json` anexado à última release
(`src/atualizacao.rs`, independente das listas)
(só aceita links de release do GitHub).

O app não traz endereço de lista nenhum. Na primeira abertura as telas mostram
"Bem-vindo ao Saimo!" com **Adicionar lista** e **Endereços do Saimo**:

- **Adicionar lista** (`src/minhas_listas_tela.rs`): um link **M3U** (só ele já
  basta) ou **servidor + usuário + senha** (Xtream; usuário e senha são opcionais,
  só para listas que pedem login). Cole direto um link
  `…/get.php?username=…&password=…` e o app o reconhece como conta Xtream
  (`src/xtream.rs`): lê os canais pela API do servidor (`player_api.php`, com as
  categorias) ou, se ela não responde, pelo M3U. Cada canal ganha as fontes
  `.m3u8` e `.ts`. A conta é guardada como esse link, então viaja pelo Saimo
  Connect como qualquer outra lista.
- **Filmes e séries das listas** (`classificar.rs`, `acervo_lista.rs`): cada item de uma
  lista M3U ou conta Xtream é classificado em canal, filme ou episódio pelas regras de
  `SaimoPlayer/docs/listas-m3u.md` (tipo declarado, caminho `/movie/` `/series/`,
  extensão de vídeo, grupo + marca S01E02). Os canais vão para o Ao vivo; filmes e
  séries viram um acervo no formato Saimo na pasta `minhas-listas/<id>-acervo/`, com
  capa (`tvg-logo`, menos a genérica do provedor) e o grupo como gênero, e o `vod` lê
  esse acervo junto do publicado. Conta Xtream: canais pela API, filmes e séries pelo
  M3U completo da conta. Gabarito comum em `tests/dados/classificar.*`.
- **Endereços do Saimo** (Ajustes > Listas, `src/listas.rs`): os dois endereços
  no formato do Saimo (o link novo é testado antes); salvar um campo em branco
  desliga aquela lista (arquivo `link-canais.txt`/`link-filmes.txt` com a marca
  `desativado`). Quem já usava um endereço o mantém. Na sincronia pelo Saimo
  Connect, quem nunca escolheu (`listas-em.txt` 0) adota o que o outro enviou.

Lista desligada: estado vazio e nenhum pedido de rede. No formato do Saimo, O endereço de canais serve `catalogo.txt`, `restritos.txt`, `radios.txt` e
`guia.txt` (tabelas do guia por canal); o de filmes serve a pasta `vod/`.

## Ao vivo: filtro de lista

- **Filtro de lista no Ao vivo:** escolha todas as listas ou só uma que você colocou (lista principal, "Minhas listas" ou addon de canais). Fica no painel de canais, abaixo da busca.

## Visual

O mesmo desenho da TV Box, refeito para mouse e teclado (`src/tela/`):

- **Menu do topo** igual em todas as telas: o ícone, Buscar, Início, Ao vivo,
  Eventos, On Demand, Favoritos, Rádios, a engrenagem dos Ajustes e o relógio.
  A aba da tela atual fica num fundo claro; a do mouse, branca com o texto
  escuro, como o foco da TV. Os ícones são os Material da TV Box, lidos do
  mesmo `pathData` e rasterizados no app (`src/tela/icones.rs`).
- **Páginas em fileiras** (Início, On Demand, Filmes, Séries, Animes, Doramas,
  Eventos, Rádios e a busca): o destaque em cima com a imagem larga do título
  em foco, a nota, o ano, as temporadas, os gêneros e a sinopse; embaixo, as
  fileiras de capas, de canais ao vivo, de categorias (colagem de capas com a
  cor de cada uma) e de jogos. Passar o mouse num cartão é o foco da TV; as
  setas das pontas rolam a fileira; o botão direito favorita.
- **On Demand**: as quatro categorias, "Continue assistindo", os destaques, os
  gêneros de filmes e o "Explorar" com cada acervo de A a Z. Cada categoria
  abre a página dela (lançamentos, um gênero por fileira com "Ver todos") e a
  grade de A a Z com busca e os filtros da TV Box (ver "Filtros iguais aos
  da TV Box"), com dados do `detalhes.txt` do catálogo (`src/info_titulos.rs`).
- **Ao vivo**: o vídeo na janela inteira; a lista de canais por cima com as
  seções em pílulas, número, logo, programa e andamento; embaixo, o canal com
  o programa, o que vem a seguir e os botões redondos (canais, lista, guia,
  multi tela, fontes, áudio e legendas, preencher, som, janelinha, tela cheia).
  O guia cobre a tela com os canais de um lado e a programação do outro.
- **Player**: a logo do título (TMDB) sobre a linha do tempo, que engrossa no
  mouse e mostra para onde vai; os botões em pílula; e o painel de episódios
  (tecla E) com as temporadas e as imagens das cenas.
- **Ficha e página da série** como a da TV: fundo largo, capa, selos, botões,
  sinopse, elenco; na série, as temporadas em pílulas e os episódios em
  cartões com a imagem da cena, nome, duração, sinopse, andamento, a marca de
  visto e uma pílula por versão (dublado, legendado).
- **Rádios** (`src/radios.rs`): a lista `vod/radios.txt` do SaimoPlayer, nas
  fileiras da TV (ouvidas por último, por estilo e de A a Z). A rádio toca no
  mpv do vídeo só com o som e continua enquanto se navega; o nome dela fica
  perto do relógio, com o botão de parar.
- **Ajustes**: preencher a tela, velocidade, som, idioma preferido da legenda,
  procurar atualização, atalhos e tela cheia.

A escala acompanha a janela: o desenho é pensado para 1280 pontos de largura,
e uma janela maior (ou a tela cheia) aumenta tudo junto, em degraus de 5%.

## Abertura

Ao abrir, a marca animada (a mesma abertura aprovada, `assets/abertura.mp4`,
1920x1080, 4,6 s) toca na janela inteira pelo mpv do app, sem som e cobrindo
a tela, sobre o azul-marinho do fundo do vídeo; no fim a marca se dissolve no
azul e o app aparece por baixo. Clique ou qualquer tecla pula. O vídeo vai
dentro do executável e é gravado no Temp na primeira vez, então não há arquivo
para o pacote esquecer; se o mpv não começar em 1,5 s a abertura sai sozinha,
e o último canal só volta a tocar depois dela (`src/abertura.rs`).
`SAIMO_SEM_ABERTURA=1` abre sem ela.

## Tocando agora no Windows

O que está no ar aparece no quadro de mídia do Windows (junto do volume, na
tela de bloqueio e em programas que mostram o que está tocando): canal com a
logo e o programa do guia, filme e série com a logo do título, do TMDB, como
na TV Box (pt, senão en, senão sem idioma; a capa quando não há logo)
(`src/midia.rs`, `src/ficha.rs`). Filme e
série pausam por ali; ao vivo o quadro não oferece pausa.

## Placa de vídeo e falhas

O app não escolhe a placa de vídeo: em notebook com placa integrada e
dedicada, quem decide é o Windows (Configurações > Sistema > Tela > Elementos
gráficos). A 2.3.0 forçava a dedicada (`NvOptimusEnablement` /
`AmdPowerXpressRequestHighPerformance` exportados no `.exe`) e decodificava
com D3D11VA/NVDEC em todos os codecs; em alguns notebooks o app fechava
sozinho depois de alguns instantes, e só parava abrindo pela integrada. Voltou
a decodificação segura do mpv (`hwdec=auto-copy-safe`), sem forçar placa.

Se o app cair por um erro dele, a causa fica em `falhas.txt`, na pasta de
dados do app (`%APPDATA%\SaimoTV`). Queda dentro do driver de vídeo não passa
por ali: essa aparece no Visualizador de Eventos do Windows (Logs do Windows >
Aplicativo).

## Troca de fonte dos canais (2.7.1)

- Sintonizar começa pela **fonte que tocou da última vez** naquele canal
  (`fonte_preferida::do_canal`, gravado em `fonte-canal.json`), como no Mac e na TV
  Box. Antes começava sempre na fonte 1: fonte 1 fora do ar custava 14 s por canal.
- A régua (`/hls`) responde 502 na hora quando a lista não vem, em vez de mandar o
  mpv tentar sozinho (até 20 s por fonte morta). Sondagem de todas as fontes do
  catálogo com o mesmo agente (`cargo test -- --ignored sonda`): toda fonte que a
  régua não baixa também não abre no curl.
- Lista de "manutenção" (fechada e com menos de 60 s, ou com manutenção/offline no
  nome) conta como fonte fora do ar, mesma regra do Mac.
- Fonte que vinha tocando há mais de um minuto e cai é **reaberta** antes de trocar;
  todas falhando, uma segunda volta antes de desistir.
- O app abre na **tela inicial** (como Mac e TV Box), com o último canal guardado
  para quando a pessoa vai ao Ao vivo; o logo do Saimo no topo; gêneros sem números
  nem nomes repetidos.

## Saimo Connect (controle pelo celular)

Connect 2: o celular escolhe a fonte numa lista (canal ou filme) e favorita o canal
(`recursos` em `estado_para_o_celular`, comandos `fonte` com `indice` e `favorito`).

Sincronia pelo Saimo Connect (`{"t":"dados"}`, mesmo formato na TV Box, Mac, Windows e celular): ao conectar e a cada mudança vão onde parou em filmes e episódios, títulos favoritos, canais favoritos, os dois endereços das listas (vale o escolhido por último; quem nunca escolheu fica com o do outro aparelho) e as listas adicionadas por link (união; a que veio de arquivo fica só no aparelho). Código em `src/sincronia.rs`; o horário de cada progresso fica em `progresso-quando.json` e o dos endereços em `listas-em.txt`.

Fontes sem endereço à mostra: as listas de fontes (canais e filmes) mostram só
"Fonte N", o nome da fonte (ex.: "Temporada 3") e a qualidade; nunca o servidor
nem o endereço.

O app Saimo do celular acha este computador e manda nele exatamente como manda
na TV Box: o mesmo servidor do `Connect.kt`, na porta **8999**
(`src/connect/`, e o lado do app em `src/controle.rs`).

- **Descoberta**: o celular varre a rede pedindo `GET /info` a cada endereço
  (`"app": "saimo-tv"`, o id deste computador, gravado em
  `%APPDATA%\SaimoTV\connect-id.txt`, e o nome "Saimo TV - <nome do PC>").
  Não há anúncio mDNS: o app do celular não procura por ele, só pela varredura.
- **Permissão**: igual à TV Box, o celular na mesma rede entra direto, sem PIN
  nem pergunta na tela. Ele fica lembrado
  (`connect-celulares.txt`); **Ajustes > Saimo Connect > Esquecer todos os
  celulares** apaga a lista e derruba quem está ligado.
- **Queda ao abrir o On Demand (2.5.10)**: `generos::sem_ano` fatiava o título pelos
  últimos 6 *bytes*; um título terminado em `)` com letra acentuada nessa ponta
  ("Como Vender Drogas Online (Rápido)") caía no meio do `á` e o pânico, dentro do
  laço de eventos do Windows, abortava o app. Agora confere o ano pelos bytes sem
  fatiar o texto (testes em `generos::testes_sem_ano`), os outros cortes por byte
  de texto vindo da rede usam `.get()`, e o desenho de cada tela roda em
  `catch_unwind` (`App::ui`): se uma tela cair, o quadro é descartado, a queda vai
  para `falhas.txt` e o app volta para o Ao vivo; só 3 quadros seguidos com falha
  deixam o pânico subir.
- **Setas do celular = teclado**: setas, OK e Voltar entram como teclas de
  verdade no quadro seguinte (`teclas_do_celular` + `raw_input_hook`), então
  valem a lógica do app e a navegação de foco do egui, igual ao teclado físico.
  Ajustes (sem foco próprio) foca a primeira linha na primeira seta; a linha
  acende com o foco (`tela::aceso`). Só campo de texto conta como "escrevendo"
  (`text_edit_focused`): antes, qualquer botão em foco perdia o foco na seta.
- **Controle remoto** (WebSocket `/ws`, escrito à mão como o da TV Box):
  trocar de canal (inclusive em cada metade da multi tela), ligar e desligar a
  multi tela, escolher a tela em foco, abrir filme ou episódio do acervo (pela
  chave `saimo|m|letra|título|ano`; fora do acervo, pelo endereço que o celular
  manda), pausar, avançar, trocar de fonte, volume, digitar na busca e as
  teclas do controle. As teclas do controle passam pelo mesmo caminho do
  teclado (`App::tecla`), então fazem o que o teclado faz — o código da lista
  restrita inclusive só vale digitado, e o estado nunca mostra canal escondido.
- **Espelho**: o estado (o que toca em cada tela, a fonte com referer e agente,
  o programa do guia, filme com posição e duração, volume, quem ouve no
  celular) vai para o celular a cada mudança.
- **Som da TV no celular**: o celular toca o mesmo canal sozinho e acerta o
  passo pela régua comum. Enquanto algum celular ouve, a cada segundo vai
  `{t:"pos", screens:[{idx, st, playing}]}` com o `st` de cada tela, e o
  `ping` devolve a hora daqui para o celular medir a diferença dos relógios.

### A régua comum com o mpv

A TV Box sabe pelo ExoPlayer qual trecho do HLS está tocando; o mpv não diz.
Por isso o ao vivo em HLS daqui toca pela mesma rota `/hls` que o celular usa
(`http://127.0.0.1:8999/hls?u=...&tv=<mpv>`):

1. a lista passa pelo `Historico` (o mesmo da TV Box): dois minutos de trechos
   lembrados e, sem marca de horário no canal, uma marca contínua por trecho a
   partir das durações reais. Celular e computador leem a mesma régua;
2. o app lê os primeiros bytes de cada trecho que o mpv vai tocar e guarda o
   primeiro carimbo de tempo (PTS) do vídeo dele;
3. o mpv abre o canal com `rebase-start-time=no`, então a posição dele
   (`time-pos`) é o próprio PTS. O trecho no ar é o de PTS logo antes da
   posição, e `st` = começo do trecho na régua + o que já tocou dele.

Os pedaços continuam vindo direto da origem: só a lista passa por aqui. Se a
lista não abrir pela rota, o mpv é redirecionado para o endereço original e o
canal toca como antes, só sem a régua. Filme usa a posição; rádio que não é
HLS e fonte que não é HLS ficam sem régua (o celular toca, sem acertar o passo).

Conferido no Mac contra canais reais da lista: o PTS lido pelo app é o mesmo
que o FFmpeg entrega pela lista da rota, e o `time-pos` do mpv 0.41 aberto
como o app abre cai sempre dentro do trecho certo — o `st` andou junto com o
relógio, com menos de 50 ms de variação em 30 s e passando por cinco trechos.

### Firewall do Windows

Na primeira vez que o Saimo TV abre, o Windows pergunta se ele pode usar a
rede. Marque **Redes privadas** e permita: sem isso o celular não acha o
computador (o resto do app, inclusive o ao vivo pela rota local, funciona do
mesmo jeito). Se a pergunta foi recusada: Segurança do Windows > Firewall e
proteção de rede > Permitir um aplicativo pelo firewall > Saimo TV > Privada.

Para testar num computador que já tem algo na porta 8999:
`SAIMO_CONNECT_PORTA=18999` (o celular só procura a 8999). `SAIMO_SEM_CONNECT=1`
abre o app sem o servidor. O servidor de verdade, com um cliente de fora:
`SAIMO_CONNECT_PORTA=18999 cargo test servidor_de_verdade -- --ignored --nocapture`.

## Novidades da 2.1.2

- **Multi tela**: dois canais ao vivo lado a lado (botão da barra ou tecla D).
  A tela em foco tem a borda colorida, o som, a lista e o teclado; clicar na
  outra (ou T) troca. Cada tela troca de fonte sozinha quando a dela cai. Cada
  mpv desenha num framebuffer próprio, copiado para a metade dele da janela.
- **Acervo leve**: a grade e as fileiras são montadas uma vez e guardadas até
  algo mudar (antes, filtrar e ordenar trinta mil títulos a cada quadro);
  as fileiras do Início só desenham os cartões à vista; as capas baixam por
  seis baixadores, a mais recente primeiro, em vez de uma thread por capa.
- Abrir filmes, séries ou qualquer seção do acervo para o que está tocando;
  voltar ao "Ao vivo" retoma o canal.
- Ir a Animes ou Doramas e voltar a Séries não deixa mais a série esperando
  para abrir; as coleções ficam guardadas e não são baixadas de novo.

## Novidades da 2.0

- **Legendas do OpenSubtitles** em filmes e séries (pt-BR, pt-PT, inglês, espanhol), com
  ajuste de sincronia, no menu A/V (`src/legendas.rs`); sem chave nem cadastro
- **Pular abertura e recapitulação** com os tempos do
  [TheIntroDB](https://theintrodb.org) (`src/pulos.rs`): o botão aparece só
  quando o trecho foi marcado para aquele episódio. Enter pula.
- **Próximo episódio** nos créditos, seguindo sozinho em 10 s. Enter assiste
  agora, Esc dispensa. Sem créditos marcados, o cartão sobe nos últimos 30 s.
- Episódio que acaba emenda no seguinte, na mesma versão (dublado/legendado).
- O episódio seguinte toca pela mesma fonte que vinha tocando: a do mesmo
  provedor (host), senão a da mesma posição, senão a ordem de sempre; as outras
  ficam de reserva. Vale por série, na sessão (`src/fonte_preferida.rs`).
- Fonte que "termina" nos primeiros 30 s é tratada como quebrada: vai para a
  próxima em vez de fechar.
- Abre no último canal assistido.
- Ao vivo não pausa: o botão de pausa e o Espaço só valem para filme e série.
- Trocar de canal não derruba mais a fonte nova: o fim do arquivo anterior
  (motivo STOP do mpv) era lido como queda, e o canal passava por todas as
  fontes em um segundo até dizer que estava fora do ar. `mpv::Vigia` só conta
  o fim do arquivo que está no ar, e por erro ou fim de verdade.
- Guia sem "No Data" no lugar do programa.

## Minhas listas

Em Ajustes > Minhas listas a pessoa cola o link de uma lista `.m3u` comum ou toca em "Escolher arquivo"
(`.m3u`, `.m3u8`, `.txt`; até 30 MB); os
canais entram em Ao vivo na seção "Minhas listas" (até 10 listas, 20.000 canais
cada) e tocam pelo mpv como os demais, com referer, agente e filtros do app. A
lista fica só neste computador, em `SaimoTV/minhas-listas` (`indice.json` + um
arquivo por lista), abre sem rede e é baixada de novo ao abrir o app quando passa
de 12 h. Canais com grupo ou nome adulto (exceto "Adult Swim") vão para "Adulto",
que só aparece depois do desbloqueio; fontes ClearKey saem (o mpv não monta
licença). O seletor é o nativo do
Windows (`GetOpenFileNameW`, em `src/seletor.rs`, pela crate `windows` que o projeto já usa;
roda numa thread). Lista de arquivo não guarda caminho nem link, não se atualiza
sozinha e "Atualizar" reabre o seletor.
**Editar** (3.5.11): cada lista mostra o link (ou "Veio de um arquivo") e tem o
botão Editar, que põe nome e link no formulário para trocar. Link novo é baixado
antes (`minhas_listas::trocar_link`, em segundo plano); se não abrir, fica a
lista de agora; o antigo vai para as remoções. Só o nome: `renomear`. Link
repetido é recusado (`Erro::Repetida`).
Código: `src/minhas_listas.rs` (leitor, download, armazenamento; testes contra
`tests/dados/edge.*` e, quando existe, o `br.m3u` do scratchpad) e
`src/minhas_listas_tela.rs` (a janela). `SAIMO_FOTO_TELA=minhas-listas` fotografa a janela.

## Testes

```bash
cargo test                                      # lógica, sem rede
cargo test bateria -- --ignored --nocapture     # contra a rede de verdade
```

A bateria sonda a lista publicada (até três fontes por canal), uma amostra do
acervo e o TheIntroDB, e lista o que está fora e por quê. Serve para separar
"o app está quebrado" de "a fonte caiu".

Para ver as telas no Mac sem o mpv: `SAIMO_DEMO=1 SAIMO_ABA=ondemand cargo run`.
A foto de cada tela sai com `SAIMO_FOTO=arquivo.png SAIMO_FOTO_TELA=<tela>`,
onde a tela é `inicio`, `ondemand`, `filmes`, `explorar`, `eventos`, `radios`,
`buscar`, `ajustes`, `ficha`, `serie` (com `SAIMO_FOTO_ANTES=10`), `aovivo`,
`guia` ou `player` (estas três com `SAIMO_DEMO=1`). `SAIMO_FOTO_TECLAS=Right,Down,...`
aperta uma tecla por segundo antes da foto; `SAIMO_FOTO_CANAIS=<endereço>` (com `aovivo`) e
`SAIMO_FOTO_FILMES=<endereço>` (com `buscar`) escolhem a lista só para a foto.

| Peça | O que faz |
|---|---|
| `src/main.rs` | estado do app, teclado, troca de fonte |
| `src/tela/` | desenho: menu do topo, páginas em fileiras, grade, ao vivo, player, ficha e série |
| `src/tela/icones.rs` | os ícones Material da TV Box, rasterizados do `pathData` |
| `src/radios.rs` | as rádios da lista publicada, estilos e ouvidas por último |
| `src/mpv.rs` | ponte com o libmpv, carregado da DLL em tempo de execução |
| `src/connect/` | Saimo Connect: servidor na porta 8999, WebSocket, rota `/hls` e a régua comum |
| `src/controle.rs` | o que o celular manda fazer e o estado que volta para ele |
| `src/abertura.rs` | a abertura animada ao abrir o programa |
| `src/midia.rs` | quadro de "tocando agora" do Windows: título e logo |
| `src/catalogo.rs` | a mesma lista publicada dos outros aplicativos |
| `src/listas.rs` | os dois endereços de lista (padrão de fábrica, troca, desligar): normalização, teste, gravação, migração e apagar cache |
| `src/telemetria.rs` | Saimo Monitor, plataforma `windows` |
| `src/atualizacao.rs` | lê o `versao.json` da última release, download pelo navegador (só links de release do GitHub) |
| `src/pulos.rs` | TheIntroDB: abertura, recapitulação e créditos |
| `src/legendas.rs` | OpenSubtitles pelo id do TMDB (via `vod/imdb/`) |
| `src/vod.rs`, `src/progresso.rs` | acervo e onde cada título parou |
| `src/eventos.rs` | agenda do Saimo com os placares da ESPN |

## Versões

egui/eframe 0.36 (os painéis agora são desenhados dentro do `Ui` que o
`eframe::App::ui` recebe), ureq 3 para a rede e libloading 0.9 para carregar a
libmpv. Compila sem nenhum aviso, e o `cargo clippy` também passa limpo.

## Montar o pacote

Do próprio Mac, com o mingw-w64 (`brew install mingw-w64`):

```bash
cd "/Volumes/SSD 1TB/DEV/Saimo/SaimoWin" && ./empacotar.sh
```

Sai `dist/SaimoTV-Instalador.msi`: o executável, a `libmpv-2.dll` e o
instalador que põe os dois em `%LOCALAPPDATA%\Programs\Saimo TV`, com atalho
no menu Iniciar e na Área de Trabalho, ficha em "Aplicativos instalados" e
desinstalação pelo painel do Windows. Instala sem senha de administrador,
porque instala só para quem está usando o computador.

Precisa do `wixl` (`brew install msitools`). As telas do assistente estão em
`instalador/ui`, que é a cópia traduzida das do WiX. O `--baixar` pega a
biblioteca do mpv de novo (compilação oficial do shinchiro/mpv-winbuild-cmake).

## Linux

O mesmo código do Windows, então a tela é a mesma em tudo: abas, fileiras,
Ao vivo com guia, On Demand com ficha e player, Rádios, Eventos, Ajustes,
Minhas listas e Saimo Connect. Muda só o que é do sistema:

| O quê | Windows | Linux |
|---|---|---|
| Vídeo | `libmpv-2.dll` ao lado do .exe | a libmpv do AppImage, ou `libmpv.so.2`/`.so.1` do sistema |
| OpenGL do mpv | `wglGetProcAddress` | `eglGetProcAddress` (Wayland e X11) ou `glXGetProcAddressARB` |
| Fonte | Segoe UI do sistema | Roboto Regular/Medium embutida (a mesma da TV Box e do Roku) |
| Dados | `%APPDATA%\SaimoTV` | `~/.local/share/SaimoTV` (`$XDG_DATA_HOME`) |
| Escolher arquivo de lista | `GetOpenFileNameW` | zenity, kdialog ou yad |
| Abrir link | `ShellExecuteW` | `xdg-open` |
| Atualização (`versao.json`) | `windows` | `linux` (x86_64) e `linux-arm64` |

Pacotes (`./empacotar-linux.sh`, roda no Mac):

- `SaimoTV-Linux-x86_64.AppImage` e `SaimoTV-Linux-aarch64.AppImage`: qualquer
  distro de 2022 para cá, já com a libmpv do Ubuntu 22.04. Fica do sistema o
  que conversa com o driver de vídeo (Mesa, X11, Wayland, DRM, VA-API), o som,
  as fontes e a libstdc++: levar versão velha deles quebra o vídeo de quem tem
  distro nova. As bibliotecas levadas se acham pelo `RUNPATH=$ORIGIN`, sem
  `LD_LIBRARY_PATH`, que vazaria para o navegador e o seletor de arquivo.
- `saimo-tv_<versão>_amd64.deb` e `_arm64.deb` (no release:
  `SaimoTV-Linux-amd64.deb`/`-arm64.deb`): Ubuntu, Debian, Mint, Pop!_OS.
  Usam a libmpv da distribuição (`Depends: libmpv2 | libmpv1`).

O binário é compilado com `cargo zigbuild` para glibc 2.31 (Ubuntu 20.04,
Debian 11) e só depende da libc: janela, OpenGL e mpv são carregados na hora.
Precisa de `cargo install cargo-zigbuild`, `brew install zig squashfs`,
`rustup target add x86_64-unknown-linux-gnu aarch64-unknown-linux-gnu`, e de
dois insumos fora do git (pasta `mpv/`):

- `mpv/linux-x86_64/` e `mpv/linux-aarch64/`: saem de
  `scripts/montar_mpv_linux.sh`, rodado num Linux com debootstrap (a VM de
  teste: `limactl shell saimo-linux`).
- `mpv/appimage/runtime-x86_64` e `runtime-aarch64`: o runtime oficial do
  AppImage (github.com/AppImage/type2-runtime, release `continuous`).

As duas versões da libmpv valem: o app lê `mpv-version` e só manda o
argumento `index` do `loadfile` do mpv 0.38 em diante, e a estrutura de
inicialização do OpenGL leva o campo `extra_exts` que a libmpv 1.x lê.
`SAIMO_MPV_LOG=arquivo` grava o log do próprio mpv.

Testado numa VM Ubuntu 26.10 ARM64 (Lima, Xvfb): `.deb` e AppImage abrem,
canal ao vivo e filme tocam, teclado e mouse respondem; o x86_64 num Ubuntu
22.04 amd64 emulado abre e carrega a libmpv do pacote.

## Rodar no Mac para conferir a interface

O binário do Mac serve para ver lista, busca e teclado sem um PC por perto:

```bash
cargo run --release
cargo test                                   # inclui a leitura do TheIntroDB
cargo check --target x86_64-pc-windows-gnu   # confere o alvo de verdade
```

`SAIMO_MPV` aponta para outra biblioteca do mpv e `SAIMO_SEM_TELEMETRIA=1`
impede que o teste vire aparelho no painel.

Foto de uma tela num tamanho de janela: `SAIMO_FOTO=saida.png SAIMO_FOTO_TELA=boas-vindas SAIMO_FOTO_TAMANHO=800x480 cargo run`.
A janela abre com 1280×720 pontos e, se não couber na tela (notebook de 1366×768 com escala de 125–150%), maximiza no primeiro quadro (`janela_cabe_na_tela`). Nas boas-vindas, com os cartões um embaixo do outro, "Entrar sem login" vem primeiro: embaixo do cartão da conta ele ficava fora da tela.

## Telemetria por amostra

O monitor é cobrado por pedido, então só uma fatia estável dos aparelhos fala
com ele (`src/telemetria.rs`). A conta é a mesma do servidor (`amostrado` no
`worker.js`): FNV-1a de 32 bits sobre o `deviceId` em minúsculas, e entra quem
tem `hash % 10000 < amostraPct * 100`. O percentual vem de `telemetria.json`
(arquivo estático do monitor, de graça), relido no máximo uma vez por dia e
guardado em `amostra.json` na pasta do app; sem leitura vale 5%. O `/v1/hello`
também pode mandar `amostraPct`/`amostra`.

- Fora da amostra: nada vai ao monitor (nem olá, nem batida, nem evento), menos
  um relatório de quebra (`crash`), que vale de todos.
- Na amostra: como antes, mas a batida extra (pausa, troca de título, parada)
  sai no máximo uma a cada 30 s; a do relógio segue o `heartbeatSeconds` do
  olá, e a do fechamento sai sempre.
- `/v1/fontes` (servidores desligados): no máximo uma leitura por hora, com a
  última lista boa guardada em `fontes_desativadas.json` — reabrir o app dentro
  da hora não pergunta de novo.
- `/v1/eventos`: ver Eventos abaixo.

Teste da conta: `cargo test telemetria`.

## Eventos

A mesma tela de Eventos da TV Box e do celular (menu do topo ou Tab depois de
Doramas). Duas fontes, buscadas juntas fora da thread do desenho: a agenda do
Saimo (`eventos-extra.json`) diz em que canal cada jogo passa (nenhum site de
streaming de terceiros é consultado), e os placares da ESPN (23 ligas)
dizem se já começou, o placar e o tempo de jogo, e trazem escudos melhores.

- Só entra jogo cujo canal está na lista (o fim do endereço do player, sem
  hífen, contra o nome do canal sem espaço; igual primeiro, depois "contém").
  Canal adulto fica de fora; jogo sem canal ou encerrado sai.
- O jogo da ESPN é o dos mesmos times, em qualquer ordem (nome sem acento e sem
  siglas como FC, EC, SP), começando a menos de quatro horas.
- Escudos e logos do 365scores são pedidos em 256 px e qualidade máxima, em vez
  dos 24/34 px borrados que a agenda manda.
- Grupos: Ao vivo agora, Começa em breve (até 2 h), Hoje mais tarde, Amanhã e
  Próximos dias, com o resumo "N jogos nos canais da lista · M ao vivo".
- O cartão mostra a liga, o selo "AO VIVO" com o tempo de jogo (ou "21:30",
  "amanhã 16:00", "sáb 16:00"), os escudos (a inicial quando falta), o placar
  ou o X, e o canal. Clique ou Enter abre o canal ao vivo.
- Só busca com a tela aberta e o app na frente: na hora ao abrir (se a última
  busca tem mais de um minuto) e depois a cada três minutos.

Para conferir contra a rede: `cargo test agenda_com -- --ignored --nocapture`.

## Guia e acervo

O guia sai das mesmas fontes dos outros aplicativos: meuguia.tv para a TV aberta
e os canais grandes, o guia da própria Pluto TV casado pelo id que está no link
do canal, e dois feeds XMLTV para o resto. Fica guardado por seis horas.

Filmes e séries vêm do acervo publicado em `vod/`, fatiado por letra, com capa
do TMDB (a mesma busca pontuada do TV Box), favoritos e "continuar de onde parou".
Visto por último num add-on (`vistos_por_addon.json`, em `addons_tela.rs`): o Continue assistindo abre pelo add-on, mesmo que o título também exista no acervo; ver pelo acervo desmarca.

A capa é procurada só para as linhas visíveis: a letra "A" tem 2.672 filmes.


## Quando o app "abre e fecha"

A pasta de dados do app (`%APPDATA%\SaimoTV`) guarda as pistas:

- `inicio.txt` (e `inicio-anterior.txt`): as etapas da abertura, com a placa de vídeo e a versão do
  OpenGL que a janela recebeu. A última linha diz até onde o app chegou.
- `falhas.txt`: pânico do Rust, queda nativa (`queda nativa 0xC0000005 em nvoglv64.dll+0x...`, o mesmo
  "módulo com falha" do Visualizador de Eventos) e erro ao abrir a janela (que também mostra uma caixa
  de aviso, em vez de o app só sumir).
- Modo seguro automático: se a abertura anterior não chegou a 90 segundos sem fechar direito, a
  seguinte sobe com menos recursos. Cada queda seguida tira mais um: 1 = decodificação por software
  (`hwdec=no`); 2 = sem os controles de mídia do Windows; 3 = sem o Saimo Connect. Uma abertura de 90
  segundos (ou um fechamento normal) zera a contagem. A queda anterior vai ao monitor (evento `crash`).

## Perfis, Kids e controle parental (3.2.0)

Contrato comum dos apps: `SaimoPlayer/docs/perfis.md`. Até 10 perfis, cada um com avatar (21, de
`SaimoPlayer/docs/avatares`), os seus favoritos, onde parou e recentes; listas, fontes e ajustes valem
para o aparelho todo. O perfil principal usa os dados de antes (ninguém perde nada ao atualizar).
Com 2 ou mais perfis o app abre em "Quem está assistindo?". Perfil Kids: só filmes e séries com
classificação até 12 anos (sem classificação, escondido), nada adulto, sem addons; sair dele,
gerenciar perfis e abrir os Ajustes pedem um código de 4 dígitos (guardado como SHA-256). A faixa etária do Kids (`idadeMax`: Livre, 10, 12, 14 ou 16; padrão 12) vale no filtro de classificação. Desde a 3.5.7 qualquer perfil (o principal também) pode ter um PIN opcional de 4 dígitos, no mesmo formato: pede o PIN para entrar, editar e apagar; tirar o PIN é editar. `codigo` e `idadeMax` viajam pelo Connect e pela conta. Controle
parental visível no fim dos Ajustes, discreto: senha padrão 0000, trocável; no Kids nunca libera.

Aqui: `src/perfis.rs` (pasta `perfis/<id>/`, SHA-256 próprio, sincronia direto nos arquivos de cada perfil), `src/tela/perfis.rs` (tela por cima de tudo); trocar de perfil reabre o programa. `SAIMO_FOTO_TELA=perfis` e `perfis-gerenciar` fotografam a tela.

## Brilho do app

`src/brilho.rs` (Ajustes > Aplicativo > Brilho do app e Saimo Connect): véu preto desenhado por
cima de tudo, 0 a 100, guardado em `brilho.txt`. Em até 5% qualquer tecla ou clique só acende a
tela, devagar.

## Conta Saimo (opcional)

Ajustes > Conta Saimo mostra o QR e o código (o celular ou o site logado aprova) e tem "Entrar com e-mail e senha". Código em `src/conta.rs` (rede em threads, a tela aplica o pacote) e `src/tela/janelas.rs`; a sessão fica em `conta.json` na pasta de dados. Teste: `SAIMO_CONTA_API=http://127.0.0.1:8787`; `SAIMO_FOTO_TELA=conta` ou `conta-senha` fotografa a janela. Contrato: SaimoPlayer/docs/conta.md. Sem conta, nada muda.

Série que chega sem ano (TVs Samsung/LG) entra no nome do acervo com qualquer ano (`nome_da_serie` em `sincronia.rs`).

Remoções (3.3.3): o que sai do Continue assistindo (a série sai inteira), dos favoritos e das Minhas listas é anotado em `src/remocoes.rs` (`remocoes.json` do perfil) e viaja no pacote, para a sincronia não trazer de volta (regras em SaimoPlayer/docs/perfis.md). Mudança vai direto num PUT (no máximo a cada 2 min); a cada 10 min só GET. O QR para quando o código vence e mostra "Gerar novo QR".

## Recursos pessoais (3.1.1)

- Estatísticas em Ajustes (tempo e títulos vistos) e estilo da legenda (tamanho, cor, posição, fundo) aplicado ao mpv.

## Ajustes da 3.3.4

- **Computador sem OpenGL na placa** (ex.: adaptador básico da Microsoft, erro "extension to create ES context with wgl is not present"): o app abre de novo sozinho com o OpenGL por software (Mesa, `mesa\\opengl32.dll` ao lado do .exe; `empacotar.sh` copia de `mpv/mesa/`). Fica marcado em `gl-software.txt` por 7 dias. `SAIMO_GL_SOFTWARE=1` força.
- **Janelas no meio da tela** (`tela::janelas::area_central`): posição fixa pela altura medida e rolagem quando não cabe. Antes, ancoradas no centro, cortavam embaixo (boas-vindas e Minhas listas com muitas listas sem o botão de salvar). `SAIMO_FOTO_TELA=boas-vindas` fotografa a de boas-vindas.
- **Setas no player**: no filme, esquerda/direita mexem no tempo só na barra (nada em foco); seta para baixo leva aos botões, onde esquerda/direita andam entre eles; seta para cima volta. No ao vivo com a lista fechada: cima/baixo trocam de canal, esquerda abre a lista, direita o guia (o padrão da TV Box).
- **On Demand**: as fileiras abrem do disco na hora e são conferidas a cada entrada (no máximo 1x por minuto); só trocam se o arquivo mudou (`destaques::novidades`).

## Fontes 4K e ordem igual ao Mac

`vod.rs` lê `marcas.txt` depois das bases: a fonte 4K vai primeiro em cada versão e a barra mostra "fonte 1/3 · 4K" (o Saimo Connect também recebe "Fonte 1 · 4K").

## Antivírus (Kaspersky "PDM:Trojan.Win32.Generic")

O Inspetor do Sistema do Kaspersky acusava o Saimo TV por comportamento, não por assinatura. O que se parecia com malware e saiu:
- Arquivos protegidos em `%APPDATA%\SaimoTV` agora são texto (`SAIMO2:` + base64 do ChaCha20-Poly1305), não bytes aleatórios; o formato antigo ainda abre. Conteúdo igual ao do disco não é regravado. Regravar dezenas de arquivos com bytes aleatórios é o padrão de sequestro de arquivos (ransomware).
- O atualizador não baixa mais um `.exe` para a pasta temporária nem roda em silêncio (`/S`): a versão nova abre no navegador.
- O definitivo é assinar o `Saimo TV.exe` com certificado de código (`scripts/assinar-windows.ps1`) e enviar o arquivo como falso positivo ao Kaspersky.

## Ao vivo e busca (3.5.13)

- **Categorias dos canais**: a fileira de pílulas ganhou setas ‹ › quando não cabe no painel, e
  ←/→ do teclado (com a lista aberta) passam de categoria. Escolher uma categoria leva a lista ao
  começo dela e põe o primeiro canal em foco, então a pílula fica marcada. Antes, as categorias
  depois de Notícias não davam para alcançar sem roda de mouse, e o pulo caía no lugar errado
  (`show_rows` somava o espaçamento entre itens à altura da linha). Com a lista aberta, → não
  troca mais a fonte do canal (isso fica no menu de fontes).
- **Busca por ator ou diretor**: com quatro letras ou mais e o termo parado meio segundo, a busca
  procura a pessoa no TMDB (`ficha::pessoas_com_nome`) e mostra a fileira "Com <nome>" só com o
  que existe no acervo (cruzado pelo id do TMDB, como a página do ator). Igual a Mac e TV Box.

## Transmitir para TV por DLNA (3.5.13)

Botão de transmitir (ícone de cast) nos controles do ao vivo e dos filmes/séries: procura TVs DLNA/UPnP
da rede (Samsung, LG, Sony, Philips, TCL, Xbox, Kodi...) por SSDP e manda o que está tocando com
SetAVTransportURI + Play (`src/dlna.rs`, sem biblioteca). A TV busca o vídeo direto da fonte. Fonte que
exige referer/agente não vai (a TV não manda cabeçalho); tenta as outras do canal. TVs antigas que
respondem com corpo vazio ganham até três tentativas. Teste na rede: `cargo test acha_tv -- --ignored --nocapture`
(só procura, não toca nada). Mesmo protocolo no Mac (`Dlna.swift`) e no celular (`Dlna.kt`).

## Filtro Origem (3.5.13)

**Origem** no alto do On Demand/Filmes/Séries (menu) e na grade (pílulas): Tudo, Saimo, cada lista da
pessoa com filmes/séries e cada add-on ativo. Cada título do índice guarda a origem (`vod::Achado.origem`,
"saimo" ou "lista:<id>"); add-on põe na grade o catálogo dele (`addons_tela::obras_do_addon`, até 12
catálogos × 100), e o título abre pela ficha do add-on. As opções são relidas no máximo a cada 2 s.
Os menus usam "⏷" (a fonte de símbolos do egui tem; o "▾" virava quadrado sem a Segoe UI).
Testes de tela: `SAIMO_FOTO_LIMPO`, `SAIMO_FOTO_LISTA=<link>`, `SAIMO_FOTO_ORIGEM=<origem>`.

## Licença

Código aberto sob a licença MIT (arquivo `LICENSE`). Bibliotecas de terceiros seguem as licenças delas.

## Arquivos protegidos (3.5.3)

Fontes, listas, add-ons, contas e caches com endereços ficam cifrados em
`%APPDATA%\SaimoTV` (`src/protegido.rs`, ChaCha20-Poly1305; a chave fica em `chave.bin`,
protegida pelo Windows/DPAPI). Arquivos antigos em texto puro ainda abrem e passam a ser
cifrados na próxima gravação. Add-on removido é anotado em `saimo_addons_removidos_v1.json`
e viaja como `addonsRemovidos` na sincronia. Categorias de canais: a roda do mouse, sobre
a faixa de categorias, rola para o lado.

## Instalador (3.5.3)

`empacotar.sh` gera `dist/SaimoTV-Windows-Instalador.exe` (NSIS, `scripts/instalador.nsi`, precisa
de `brew install makensis`). Instala só para o usuário em `%LOCALAPPDATA%\Programs\Saimo TV`, com
atalhos e desinstalador. Fim do ZIP: aberto de dentro do compactador, o app ficava sem a DLL do mpv
(o "Assistir" voltava sem abrir nada) e sem o OpenGL por software (erro "glutin ... ES context").

## Zip de volta (3.5.6)

Usuários seguiam vendo o instalador como vírus no Windows, então o release publica
`SaimoTV-Windows.zip` (gerado no fim do `empacotar.sh` por `scripts/zip_portatil.py`): pasta
"Saimo TV" com o .exe e as DLLs e um LEIAME com o passo a passo (extrair tudo antes de abrir: de
dentro do zip falta a DLL do mpv). O instalador continua sendo gerado em `dist/`, mas não sobe.
Com link .zip no `versao.json`, o app não se instala sozinho: avisa e abre o download. Na análise
do VirusTotal em 02/12/2026, o instalador da 3.5.6 deu 0 detecções e o `Saimo TV.exe` deu 1 de 68
(SecureAge). O aviso azul "O Windows protegeu o computador" (SmartScreen) é falta de reputação e de
assinatura, não detecção de vírus.

## Antivírus, motor de torrent e Debrid (3.5.5)

- **Alerta de trojan:** o instalador da 3.5.4 aparecia como `Trojan.GenericKDS.61596438` em 9 de 64 antivírus (BitDefender e os que usam o motor dele). A detecção vinha do `saimo-torrent.exe`, o motor de torrent aberto escondido ao lado do app; o `Saimo TV.exe` estava limpo (só o SecureAge, que marca quase tudo). Desde a 3.5.5 o motor é a biblioteca `saimo-torrent` dentro do próprio executável (`motor_torrent.rs` chama `iniciar_em_segundo_plano`), e o instalador não usa mais `taskkill /F`: confere se o `Saimo TV.exe` está livre e pede para fechar o app. A atualização apaga o `saimo-torrent.exe` antigo. A garantia de não haver falso positivo só vem com assinatura de código (ver ASSINATURA-E-VERIFICACAO.md) e envio de falso positivo ao fornecedor.
- **Debrid:** a caixinha de cada provedor não tinha nome e começava desmarcada; quem só colava a chave e salvava ficava sem Debrid (no celular basta colar). Agora digitar a chave liga o provedor, a caixinha se chama "Usar", e uma chave salva sem nenhum provedor ligado passa a valer. As esperas do TorBox, Real-Debrid e AllDebrid ficaram iguais às do Android (6 × 1,2 s), e se o Debrid não tiver o torrent pronto o filme toca pelo motor embutido.
- **Atualização automática (Windows):** com versão nova, "Atualizar agora" baixa o `SaimoTV-Windows-Instalador.exe` dentro do app (barra de progresso), confere o SHA-256 do `versao.json` e roda o instalador com `/S`; o app fecha, o instalador espera até 20 s o `Saimo TV.exe` ficar livre, instala por cima e abre o app de novo (`.onInstSuccess`). Se não der, reabre a versão que estava (`.onInstFailed`). Falhou o download ou o hash: o aviso mostra o erro e oferece o navegador. No Linux continua abrindo o download. Só vale a partir da 3.5.5 (quem está na 3.5.4 atualiza uma vez pelo navegador).

## Filtros iguais aos da TV Box (3.6.0)

- **Fileira "Filtrar o acervo"** no alto do On Demand e das páginas de Filmes e Séries: Todo o acervo (ou Todos de A a Z), Tipo, Gênero, Ano, Idade, Nota, País, Coleção, Origem, Assistidos e Ordem. Cada botão abre a grade já com o painel daquele filtro (`tela/paginas.rs::fila_filtros`).
- **Botões no alto da grade** ("Gênero: Todos ⏷"), que abrem um painel pela direita (setas, Enter e Esc), em `src/tela/filtros.rs`. Grade nova começa sem filtro.
- **Todo o acervo**: filmes e séries numa grade só (`Aba::OnDemand` com `explorar`).
- O mesmo título em duas pastas aparece uma vez (nome e ano). País vem da 7ª coluna do `detalhes.txt`.

## Continue assistindo (3.6.0)

Mesmas regras da TV Box (`src/progresso.rs`, com testes): o cartão toca direto; a série guarda o último episódio em `serie-atual.json`, então não some quando o episódio acaba (o cartão passa ao seguinte) nem quando o próximo mal começou; E10 vem depois do E9; anime e dorama também aparecem.

## Coleções no On Demand (3.5.11)

Filtro da grade: **coleções** em grupos, franquias (Marvel, DC, Star Wars...), estúdios e canais (Pixar, Netflix, HBO...) e temas (super-heróis, fatos reais...). Dados do `colecoes.txt` do catálogo (gerar_colecoes.py, do TMDB), lidos em `src/colecoes_vod.rs` (com teste); filtro em `App::passa_filtros` (`filtro_colecao`), painel em `src/tela/filtros.rs`.

## Canais de addon (`src/addons_canais.rs`)
Addon Stremio com catálogo de canais (tipo que não é filme nem série: `tv`, `channel`, `events`...), como o
Fenix TV, entra no Ao vivo na seção com o nome do addon (`Fenix TV`, `Fenix TV · Eventos Ao Vivo`), até 10
páginas de 100 por catálogo, de novo ao mudar os addons ligados e a cada 20 min. O canal guarda
`stremio-canal:<addon>/<tipo>/<id>`; `App::tocar` pede o vídeo ao addon em segundo plano
(`Recado::CanalDeAddonPronto`) e toca o primeiro link direto (link externo e torrent ficam fora).
Teste com rede: `SAIMO_ADDON_TESTE=<manifest.json> cargo test addons_canais -- --ignored --nocapture`.

## Listas cifradas (3.6.0)

Endereço que publica `c/k` é lido cifrado (`src/cofre.rs`, AES-256-GCM, o mesmo formato do TV Box: SaimoCatalogos/docs/listas-cifradas.md). A chave do app entra no build pelo `build.rs`, partida em três, lida de `../chaves/listas.json` (ou `SAIMO_CHAVES_LISTAS`); **sem o arquivo o programa não compila**. No disco as listas seguem cifradas por `src/protegido.rs`. Teste contra o publicado: `SAIMO_COFRE_BASE=https://…/ cargo test publicadas -- --ignored`.

## Favoritos e Continuar resistem à troca de fontes (17/12)

- Favoritos e "Continue assistindo" reencontram o título no acervo de hoje (id do TMDB, depois nome normalizado): mudar fonte, letra ou grafia não quebra mais o atalho.

## Bases antes dos links (17/12)
Episódios (e filmes) abertos direto do Continuar/Favoritos montavam os links "base:id" antes de o índice ser lido e perdiam as fontes. Agora carregam as bases primeiro.

## Canais regionais (17/12)
Modo Agrupar (padrão) / Todos / Escolher para Globo, SBT, Record e Band. Contrato: SaimoPlayer/docs/canais-regionais.md.

## Rádios: filtros
A lista `radios.txt` agora vem como `nome|endereço|logo|estilo|uf`. A tela de rádios filtra por estilo (15 estilos) e por estado, com fileiras "Rádios de <UF>"; sem as colunas novas, o estilo sai do nome da rádio.
