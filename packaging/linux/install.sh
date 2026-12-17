#!/bin/sh
# Instala o ArtApp para o usuário atual (~/.local/bin e o menu de aplicativos), sem sudo.
# A atualização interna do app troca o ~/.local/bin/artapp no lugar.
set -e
cd "$(dirname "$0")"
mkdir -p "$HOME/.local/bin" "$HOME/.local/share/applications" "$HOME/.local/share/artapp"
install -m 755 artapp "$HOME/.local/bin/artapp"
install -m 755 uninstall.sh "$HOME/.local/share/artapp/uninstall.sh"
sed "s|^Exec=.*|Exec=$HOME/.local/bin/artapp|" artapp.desktop > "$HOME/.local/share/applications/artapp.desktop"
command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$HOME/.local/share/applications" || true
echo "ArtApp instalado. Procure por ArtApp no menu ou rode: $HOME/.local/bin/artapp"
echo "Para desinstalar: sh $HOME/.local/share/artapp/uninstall.sh"
