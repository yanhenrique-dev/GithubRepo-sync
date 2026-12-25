# Empacotamento Linux — RepoDeck

## Gerar os artefatos

```bash
cargo build --release -p repodeck-desktop
packaging/linux/package.sh
```

Saída em `dist/`:

- `repodeck-<versão>-linux-<arch>.tar.gz` — layout com `usr/bin/repodeck`,
  `usr/share/applications/repodeck.desktop`, ícone em
  `usr/share/icons/hicolor/180x180/apps/repodeck.png` e licença.
- `repodeck_<versão>_<arch>.deb` — gerado automaticamente quando
  `dpkg-deb` está instalado (no CachyOS/Arch, instale `dpkg` se quiser .deb).

Para testar o script sem build release:

```bash
cargo build -p repodeck-desktop -p repodeck-server
packaging/linux/package.sh target/debug/repodeck
```

## Instalação manual (tar.gz)

```bash
tar -xzf dist/repodeck-*-linux-*.tar.gz -C /
# ou sem root:
tar -xzf dist/repodeck-*-linux-*.tar.gz -C ~/.local --strip-components=1 usr
```

O desktop entry usa `Exec=repodeck` e `Icon=repodeck`; a bandeja SNI
(KDE Plasma) usa o mesmo nome de ícone.

## Pendências de empacotamento

- macOS: `.app`/DMG (M7 restante).
- Windows: Inno Setup/ZIP portátil (M7 restante).
- Assinatura/notarização e publicação automatizada no release (M8).
