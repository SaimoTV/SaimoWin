#!/bin/bash
# Monta o instalador do Windows a partir do Mac: executável, a biblioteca do
# mpv, o OpenGL por software e um instalador (NSIS) que põe tudo no lugar.
#
# Antes isto entregava um ZIP com os dois arquivos soltos, e quem clicava no
# .exe de dentro da janela do compactador ganhava um programa sem vídeo: o
# Windows copia só o executável para o Temp e deixa a DLL para trás.
#
#   ./empacotar.sh            usa a DLL já baixada em mpv/
#   ./empacotar.sh --baixar   busca a DLL nova do mpv antes
#
# Precisa do makensis (brew install makensis).
set -euo pipefail
cd "$(dirname "$0")"

VERSAO=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
DLL="mpv/libmpv-2.dll"

for arg in "$@"; do
  case "$arg" in
    --baixar) python3 scripts/verificar_mpv.py --baixar ;;
    --assinado) [ -n "${SAIMO_ASSINAR:-}" ] || { echo 'Configure SAIMO_ASSINAR com o assinador autorizado antes de gerar uma distribuição assinada.'; exit 1; } ;;
    *) echo "Opção desconhecida: $arg"; exit 1 ;;
  esac
done
python3 scripts/verificar_mpv.py

echo "==> compilando para Windows"
# Mensagens de erro do Rust guardam o caminho de quem compilou; fora do binário.
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=/build"
cargo build --release --target x86_64-pc-windows-gnu -q
if grep -q -a "$HOME" target/x86_64-pc-windows-gnu/release/saimo-tv.exe; then
  echo "o .exe ainda tem o caminho da pasta pessoal; nada foi gerado"; exit 1
fi

rm -rf dist/SaimoTV
mkdir -p dist/SaimoTV
cp target/x86_64-pc-windows-gnu/release/saimo-tv.exe "dist/SaimoTV/Saimo TV.exe"
cp "$DLL" dist/SaimoTV/
if [ -f "mpv/vulkan-1.dll" ]; then
  cp "mpv/vulkan-1.dll" dist/SaimoTV/
fi
# OpenGL por software (Mesa llvmpipe, x64): só usado em computador sem OpenGL na
# placa/driver, que antes não abria ("extension to create ES context with wgl").
# Baixar de github.com/pal1000/mesa-dist-win (mesa3d-*-release-msvc, pasta x64):
# opengl32.dll e libgallium_wgl.dll (e libglapi.dll, se houver) em mpv/mesa/.
if [ -f "mpv/mesa/opengl32.dll" ]; then
  mkdir -p dist/SaimoTV/mesa
  cp mpv/mesa/*.dll dist/SaimoTV/mesa/
else
  echo "AVISO: sem mpv/mesa/opengl32.dll — o pacote sai sem o OpenGL por software"
fi
# Motor de torrent (SaimoTorrent, Rust): toca fonte de addon sem Debrid.
MOTOR="${SAIMO_TORRENT_DIR:-../SaimoTorrent}/target/x86_64-pc-windows-gnu/release/saimo-torrent.exe"
if [ ! -f "$MOTOR" ]; then
  ( cd "${SAIMO_TORRENT_DIR:-../SaimoTorrent}" && cargo build --release --target x86_64-pc-windows-gnu -q )
fi
cp "$MOTOR" dist/SaimoTV/saimo-torrent.exe
if [ -n "${SAIMO_ASSINAR:-}" ]; then
  "$SAIMO_ASSINAR" "dist/SaimoTV/Saimo TV.exe"
  "$SAIMO_ASSINAR" "dist/SaimoTV/saimo-torrent.exe"
fi
cat > dist/SaimoTV/LEIAME.txt <<TXT
Saimo TV para Windows $VERSAO

O que tem
  Canais ao vivo com guia de programação, e o acervo de filmes e séries com
  capa, favoritos e "continuar de onde parou".

Comandos
  Todo botão da barra mostra o atalho ao passar o mouse, e a tecla H (ou F1)
  abre a lista completa dentro do próprio app.

Onde ficou instalado
  %LOCALAPPDATA%\\Programs\\Saimo TV — só para este usuário, sem precisar de
  senha de administrador. Para remover: Configurações > Aplicativos, ou o
  atalho "Desinstalar o Saimo TV" no menu Iniciar.

Seus favoritos e o ponto onde cada filme parou ficam em %APPDATA%\\SaimoTV, e
a desinstalação pergunta antes de apagá-los.


Controle pelo celular (Saimo Connect)
  O app Saimo do celular, na mesma rede, acha este computador e controla os
  canais, os filmes, o volume e pode tocar o som no celular. Na primeira vez
  o Windows pergunta sobre o Firewall: permita em "Redes privadas". Cada
  celular novo só entra depois de você clicar em "Permitir" aqui.

O aplicativo avisa quando sai versão nova e abre o download no navegador.
TXT

echo "==> montando o instalador"
command -v makensis >/dev/null || { echo "falta o makensis (brew install makensis)"; exit 1; }
rm -f dist/SaimoTV-Windows.zip dist/SaimoTV-Instalador.msi dist/SaimoTV-Windows-Instalador.exe
LC_ALL=en_US.UTF-8 LANG=en_US.UTF-8 makensis -V2 -INPUTCHARSET UTF8 -DVERSAO="$VERSAO" -DORIGEM="$PWD/dist/SaimoTV" -DICONE="$PWD/assets/saimo.ico" \
  -DSAIDA="$PWD/dist/SaimoTV-Windows-Instalador.exe" scripts/instalador.nsi
if [ -n "${SAIMO_ASSINAR:-}" ]; then
  "$SAIMO_ASSINAR" "dist/SaimoTV-Windows-Instalador.exe"
fi
( find dist/SaimoTV -type f | sort; echo dist/SaimoTV-Windows-Instalador.exe ) | tr '\n' '\0' | xargs -0 shasum -a 256 > dist/SHA256SUMS.txt

[ -f dist/SaimoTV-Windows-Instalador.exe ] || { echo "o instalador não foi gerado"; exit 1; }
echo "pronto: dist/SaimoTV-Windows-Instalador.exe ($(du -h dist/SaimoTV-Windows-Instalador.exe | cut -f1))"
