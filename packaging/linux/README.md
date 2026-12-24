# Empacotamento Linux — GithubRepo-sync

## Gerar os artefatos

```bash
cargo build --release -p ghs-desktop
packaging/linux/package.sh
```

Saída em `dist/`:

- `githubreposync-<versão>-linux-<arch>.tar.gz` — layout com `usr/bin/githubreposync`,
  `usr/share/applications/githubreposync.desktop`, ícone em
  `usr/share/icons/hicolor/180x180/apps/githubreposync.png` e licença.
- `githubreposync_<versão>_<arch>.deb` — gerado automaticamente quando
  `dpkg-deb` está instalado (no CachyOS/Arch, instale `dpkg` se quiser .deb).

Para testar o script sem build release:

```bash
cargo build -p ghs-desktop
packaging/linux/package.sh target/debug/githubreposync
```

## Instalação manual (tar.gz)

```bash
tar -xzf dist/githubreposync-*-linux-*.tar.gz -C /
# ou sem root:
tar -xzf dist/githubreposync-*-linux-*.tar.gz -C ~/.local --strip-components=1 usr
```

O desktop entry usa `Exec=githubreposync` e `Icon=githubreposync`; a bandeja SNI
(KDE Plasma) usa o mesmo nome de ícone.

## Pendências de empacotamento

- macOS: `.app`/DMG (M7 restante).
- Windows: Inno Setup/ZIP portátil (M7 restante).
- Assinatura/notarização e publicação automatizada no release (M8).
