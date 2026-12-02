#!/usr/bin/env python3
"""
Monta dist/SaimoTV-Windows.zip: o app do Windows sem instalador (pasta
"Saimo TV" com o .exe e as DLLs), que é o que o release publica desde a 3.5.6.
Instalador NSIS sem assinatura é o que mais aparece como "vírus" nos antivírus
dos usuários; o zip não tem instalador nem nada que rode sozinho.
O LEIAME da pasta troca a parte do instalador pelo passo a passo do zip.
"""
import pathlib, shutil, zipfile

raiz = pathlib.Path(__file__).resolve().parent.parent / "dist"
origem = raiz / "SaimoTV"
saida = raiz / "SaimoTV-Windows.zip"

leiame = (origem / "LEIAME.txt").read_text(encoding="utf-8")
a, b = leiame.index("Onde ficou instalado"), leiame.index("Seus favoritos")
leiame = leiame[:a] + """Como usar (versão em zip, sem instalador)
  1. Extraia o zip inteiro (botão direito > Extrair tudo) numa pasta sua,
     por exemplo Documentos\\Saimo TV. Não abra direto de dentro do zip.
  2. Abra "Saimo TV.exe". Se quiser, clique com o botão direito nele >
     Mostrar mais opções > Enviar para > Área de trabalho (criar atalho).
  3. Se o Windows mostrar "O Windows protegeu o computador", clique em
     "Mais informações" > "Executar assim mesmo". É o aviso padrão para
     programas novos sem assinatura paga; o app não tem vírus.
  Para atualizar: baixe o zip novo e extraia por cima da mesma pasta.
  Para remover: apague a pasta.

""" + leiame[b:].replace("a desinstalação pergunta antes de apagá-los.",
                         "apagar a pasta do app não apaga esses dados.")
leiame = leiame.replace("\r\n", "\n").replace("\n", "\r\n")

saida.unlink(missing_ok=True)
with zipfile.ZipFile(saida, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
    for f in sorted(origem.rglob("*")):
        if f.is_dir():
            continue
        nome = "Saimo TV/" + f.relative_to(origem).as_posix()
        if f.name == "LEIAME.txt":
            z.writestr(nome, leiame.encode("utf-8"))
        else:
            z.write(f, nome)
print(f"pronto: {saida} ({saida.stat().st_size // (1 << 20)} MB)")
