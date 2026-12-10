#!/bin/sh
# Instala o Antigravity Launcher para o usuário atual (não precisa de sudo).
set -eu

REPO="renatormc/agy-launcher"
BASE="${AGY_LAUNCHER_URL:-https://github.com/$REPO/releases/latest/download}"
FILE="agy-launcher-linux-x86_64.tar.gz"
BIN="$HOME/.local/bin"

fail() {
    echo "Erro: $1" >&2
    exit 1
}

main() {
    [ "$(uname -s)" = Linux ] || fail "este instalador é só para Linux."
    [ "$(uname -m)" = x86_64 ] || fail "só há versão para processadores x86_64."

    tmp=$(mktemp -d)
    trap 'rm -rf "$tmp"' EXIT

    echo "Baixando o Antigravity Launcher..."
    curl -fsSL "$BASE/$FILE" -o "$tmp/$FILE" || fail "não foi possível baixar o programa."
    curl -fsSL "$BASE/$FILE.sha256" -o "$tmp/$FILE.sha256" || fail "não foi possível baixar a verificação."
    (cd "$tmp" && sha256sum -c "$FILE.sha256" >/dev/null 2>&1) || fail "o arquivo baixado está corrompido."

    tar -xzf "$tmp/$FILE" -C "$tmp"
    mkdir -p "$BIN"
    install -m 755 "$tmp/agy-launcher" "$BIN/agy-launcher"
    "$BIN/agy-launcher" --install

    echo "Pronto! Procure por \"Antigravity Launcher\" no menu de aplicativos,"
    echo "ou clique com o botão direito em uma pasta e escolha \"Abrir com Antigravity\"."
}

# Só executa depois que o arquivo inteiro foi baixado.
main
