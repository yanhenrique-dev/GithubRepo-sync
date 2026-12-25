# Empacotamento — RepoDeck v2

Os três formatos geram artefatos em `dist/` e incluem o binário desktop
`repodeck` e, quando presente ao lado dele, o servidor headless
`repodeck-server`.

| Plataforma | Script | Saída principal | Opcional |
|---|---|---|---|
| Linux | `packaging/linux/package.sh` | `repodeck-<versão>-linux-<arch>.tar.gz` | `.deb` quando há `dpkg-deb` |
| macOS | `packaging/macos/package.sh` | `RepoDeck.app` + `repodeck-<versão>-macos-<arch>.tar.gz` | `DMG` quando há `hdiutil`; `.icns` via `sips/iconutil` |
| Windows | `packaging/windows/package.ps1` | `repodeck-<versão>-windows-<arch>.zip` | instalador Inno Setup quando há `iscc` |

## Linux

```bash
cargo build --release -p repodeck-desktop -p repodeck-server
packaging/linux/package.sh
```

## macOS

```bash
cargo build --release -p repodeck-desktop -p repodeck-server
packaging/macos/package.sh
```

## Windows (PowerShell)

```powershell
cargo build --release -p repodeck-desktop -p repodeck-server
powershell -ExecutionPolicy Bypass -File packaging/windows/package.ps1
```

## Release automatizado

O workflow `.github/workflows/release.yml` roda em tags `v*` e também
manualmente (`workflow_dispatch`, publicando apenas artefatos de CI sem criar
release). Ele compila o workspace nos três SOs, roda os scripts acima, gera
`SHA256SUMS.txt` e anexa os pacotes ao GitHub Release da tag.