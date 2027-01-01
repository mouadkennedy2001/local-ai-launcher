# Linux packaging notes

The primary Linux artifact is a self-contained **AppImage** built by Tauri:

```bash
cargo tauri build --bundles appimage
```

The output is written to `target/release/bundle/appimage/aster-agent_0.1.0_amd64.AppImage`
(or the architecture-specific name of your host).

## Runtime prerequisites

The AppImage bundles the application and its bundled offline fonts, but WebKitGTK
and GTK are provided by the host distribution:

- Ubuntu / Debian: `libwebkit2gtk-4.1-0`, `libgtk-3-0`, `libayatana-appindicator3-1`, `librsvg2-2`
- Fedora: `webkit2gtk4.1`, `gtk3`, `libappindicator-gtk3`, `librsvg2`
- Arch: `webkit2gtk-4.1`, `gtk3`, `libayatana-appindicator`, `librsvg`

## Running

```bash
chmod +x aster-agent_0.1.0_amd64.AppImage
./aster-agent_0.1.0_amd64.AppImage
```

If FUSE is unavailable (common in containers or hardened systems), extract and run:

```bash
./aster-agent_0.1.0_amd64.AppImage --appimage-extract-and-run
```

## Desktop integration

`aster-agent.desktop` and `dev.aster.agent.metainfo.xml` are reference files for
system package maintainers. Tauri's AppImage includes its own desktop entry and
icon metadata at runtime. To install them manually:

```bash
install -Dm644 packaging/linux/aster-agent.desktop "$HOME/.local/share/applications/aster-agent.desktop"
install -Dm644 packaging/linux/dev.aster.agent.metainfo.xml "$HOME/.local/share/metainfo/dev.aster.agent.metainfo.xml"
```

Session history is stored in `$XDG_DATA_HOME/aster-agent/history.sqlite`
(default `$HOME/.local/share/aster-agent/history.sqlite`).
