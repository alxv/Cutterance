# Cutterance

Cutterance is a free, open-source desktop app that edits podcasts and interviews by editing the transcript. Delete a sentence and the recording follows. Everything runs on your computer. There is no account, and recordings never leave the machine.

This alpha is audio-first. It supports one to four speaker files, offline English transcription, filler and pause review, per-track noise cleanup, loudness, a names list, autosave, and WAV, MP3, SRT, and VTT export.

Repository: [https://github.com/alxv/Cutterance](https://github.com/alxv/Cutterance)

## Screenshots

Welcome screen, with recent projects that can be reopened:

![Cutterance welcome screen](docs/screenshots/welcome.png)

Bundled samples. Opening a sample copies it into Documents, so the original sample stays unchanged:

![Cutterance sample projects](docs/screenshots/samples.png)

Solo editor. Delete words in the transcript, review fillers and pauses, and export from the same window:

![Cutterance solo transcript editor](docs/screenshots/editor.png)

Two-speaker interview. Each speaker stays on a separate track, with noise cleanup and loudness on the left:

![Cutterance interview editor](docs/screenshots/interview.png)

## Usage

### Requirements

- Node.js
- Rust
- CMake
- macOS with Xcode Command Line Tools, or Windows with the tools listed below

### Run from source

```bash
git clone https://github.com/alxv/Cutterance.git
cd Cutterance
npm install
npm run tauri dev
```

On first use, download the English speech model. After that, transcription works offline.

The welcome screen includes two sample projects and the matching recordings. Opening a sample copies it into the Documents folder, so the bundled files stay unchanged. Recent projects can be reopened from the same screen.

Projects are saved under `Documents/Cutterance`. Original recordings are copied into the project and left unchanged.

### Everyday editing

1. Choose **New episode** and pick one file per speaker, or open a sample.
2. Download the speech model if it is not installed, then transcribe.
3. Click words to play from that point. Select words and cut or restore them.
4. Review fillers and long pauses before accepting them.
5. Rename speakers, shift a track, clean noise, set loudness, and keep a names list.
6. Export WAV, MP3, SRT, and VTT.
7. Close the project and reopen it later from **Recent projects**.

Keyboard shortcuts:

- Space: play or pause
- Backspace or Delete: cut the selected words
- Command/Ctrl+Z: undo
- Command/Ctrl+Shift+Z: redo
- Command/Ctrl+E: export

### Test

```bash
npm test
```

## Tutorial

Follow [TUTORIAL.md](TUTORIAL.md) for a first-session walkthrough using the bundled samples.

## Build the Windows version

Build the Windows installer on a Windows PC. This repository does not ship a prebuilt `.exe`.

### 1. Install the Windows tools

1. Install [Node.js LTS](https://nodejs.org/).
2. Install [Rust](https://rustup.rs/) with the MSVC toolchain. In PowerShell:

```powershell
winget install --id Rustlang.Rustup
rustup default stable-msvc
```

3. Install [Microsoft C++ Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) and select **Desktop development with C++**.
4. Install [CMake](https://cmake.org/download/).
5. Windows 10 and 11 usually already include WebView2. If the app window does not open, install the [WebView2 Evergreen Runtime](https://developer.microsoft.com/microsoft-edge/webview2/).
6. If an MSI build fails with `failed to run light.exe`, enable **VBSCRIPT** under Settings → Apps → Optional features → More Windows features.

Restart the terminal after installing these tools.

### 2. Clone and build

```powershell
git clone https://github.com/alxv/Cutterance.git
cd Cutterance
npm install
npm run tauri build
```

### 3. Find the installer

Tauri writes the Windows packages here:

- `src-tauri\target\release\bundle\nsis\Cutterance_0.1.0_x64-setup.exe`
- `src-tauri\target\release\bundle\msi\Cutterance_0.1.0_x64_en-US.msi`

Share the `-setup.exe` file for a normal Windows install. The first launch still needs the one-time English speech-model download.

An unsigned installer can trigger SmartScreen until the file is code-signed.

## macOS build

```bash
npm install
npm run tauri build
```

The Apple Silicon disk image is written to `src-tauri/target/release/bundle/dmg/`.

## Licence

MIT. See [LICENSE](LICENSE).

## Author

Alex
