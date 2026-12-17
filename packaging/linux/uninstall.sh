#!/bin/sh
# Remove o ArtApp instalado pelo install.sh. Os desenhos e as preferências ficam guardados.
rm -f "$HOME/.local/bin/artapp" "$HOME/.local/bin/artapp.old" \
  "$HOME/.local/share/applications/artapp.desktop"
rm -rf "$HOME/.local/bin/.artapp-atualizacao"
command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$HOME/.local/share/applications" || true
rm -rf "$HOME/.local/share/artapp/uninstall.sh"
echo "ArtApp desinstalado (seus desenhos não foram apagados)."
