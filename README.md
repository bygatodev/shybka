<p align="center"><img src="assets/logo.svg" width="128" alt=""></p>
<h1 align="center">Shybka</h1>
<p align="center">A fast, simple 3D model viewer for Windows, Linux, Mac, Android, iPhone and iPad.<br><a href="README.uk.md">Українською</a></p>
<p align="center"><a href="https://github.com/bygatodev/shybka/releases/latest/download/Shybka-setup.exe"><img src="docs/download.png" width="380" alt="Download Shybka for Windows"></a></p>
<p align="center"><a href="https://github.com/bygatodev/shybka/releases/latest/download/shybka_amd64.deb"><img src="docs/get-linux-deb.png" width="380" alt="Download: Linux .deb"></a> <a href="https://github.com/bygatodev/shybka/releases/latest/download/Shybka-x86_64.AppImage"><img src="docs/get-linux-appimage.png" width="380" alt="Download: Linux AppImage"></a></p>
<p align="center"><a href="https://github.com/bygatodev/shybka/releases/latest/download/Shybka-mac-apple-silicon.dmg"><img src="docs/get-mac-arm.png" width="380" alt="Download: Mac Apple silicon"></a> <a href="https://github.com/bygatodev/shybka/releases/latest/download/Shybka-mac-intel.dmg"><img src="docs/get-mac-intel.png" width="380" alt="Download: Mac Intel"></a></p>
<p align="center"><a href="https://github.com/bygatodev/shybka/releases/latest/download/Shybka.apk"><img src="docs/get-android.png" width="380" alt="Download: Android"></a> <a href="https://github.com/bygatodev/shybka/releases/latest/download/Shybka.ipa"><img src="docs/get-ios.png" width="380" alt="Download: iPhone, iPad"></a></p>
<p align="center"><a href="https://github.com/bygatodev/shybka/releases/latest/download/Shybka-CAD.apk"><img src="docs/get-android-cad.png" width="380" alt="Download: Shybka CAD for Android"></a></p>
<p align="center"><a href="#install">How to install</a> · <a href="https://github.com/bygatodev/shybka/releases">What's new and all versions</a></p>

![Shybka with a model open](docs/main.png)

| Pick a filament, the rest turns see-through | Negative volumes, modifiers and supports |
| --- | --- |
| ![](docs/filaments.png) | ![](docs/helpers.png) |
| **Section plane with a filled cut** | **Ruler that snaps to holes, edges and faces** |
| ![](docs/section.png) | ![](docs/measure.png) |

![Shybka on iPad and iPhone](docs/mobile.png)

*Shybka* (шибка, "SHIB-ka") is Ukrainian for a windowpane: open a file and look through.

The interface is in English and Ukrainian. It follows the system language and can be switched in settings.

## What it does

- Opens 72 file types, from STL, 3MF and OBJ to STEP, IGES and FBX
- Shows model previews instead of file icons in Windows Explorer and Linux file managers
- Understands Bambu Studio, OrcaSlicer and PrusaSlicer projects, see [below](#slicer-projects)
- Keeps recent files with previews on the start screen
- Gives sizes, area and volume in millimetres or inches
- Flips through the models in a folder with the arrow keys
- Measures with a ruler that snaps to faces, edges, holes and corners
- Cuts the model with a section plane and fills the cut
- Sends the model to a slicer or any other program, with a button of its own for your favourite
- Saves as STL, 3MF, OBJ or PLY, so it also converts STEP to STL
- Reloads the model when another program changes the file, keeping the view
- Takes snapshots, with a transparent background if you like
- Has three themes: dark, night and light
- Keeps heavy models moving smoothly: adapts drawing quality to slower graphics cards, or lets you choose between speed and quality; OpenGL 3.0 and up
- Can open files with nothing but the model on screen
- Repairs Explorer previews when something on the computer breaks them
- Finds new versions, updates with one button and shows what is new

## Slicer projects

When a 3MF file holds slicer data, a **Slicer** group appears next to the bottom bar. It shows only the buttons this model has data for:

- **Paint:** colours painted with a brush, or the plain filament colours instead
- **Filaments:** click a colour to keep it solid while everything else turns see-through; click again to bring it all back. The eye fades a single filament
- **Plates** (Bambu Studio, OrcaSlicer): all of them, one at a time, or only what lies off the plates
- **Helper parts:** negative volumes in red, modifiers in green, support enforcers in yellow, support blockers in blue

Anything hidden or see-through, and every helper part, is left out of the sizes and of saved files.

## Install

All files are in the [latest release](https://github.com/bygatodev/shybka/releases/latest).

| System | File | How |
| --- | --- | --- |
| Windows 10, 11 | [Shybka-setup.exe](https://github.com/bygatodev/shybka/releases/latest/download/Shybka-setup.exe) | Run it. Administrator rights are not needed |
| Ubuntu, Debian, Mint | [shybka_amd64.deb](https://github.com/bygatodev/shybka/releases/latest/download/shybka_amd64.deb) | `sudo apt install ./shybka_amd64.deb` |
| Other Linux | [Shybka-x86_64.AppImage](https://github.com/bygatodev/shybka/releases/latest/download/Shybka-x86_64.AppImage) | `chmod +x`, then open |
| Linux on ARM (Raspberry Pi and others, 64-bit) | [shybka_arm64.deb](https://github.com/bygatodev/shybka/releases/latest/download/shybka_arm64.deb) or [Shybka-aarch64.AppImage](https://github.com/bygatodev/shybka/releases/latest/download/Shybka-aarch64.AppImage) | The same as above |
| Mac, Apple silicon (M1 and newer) | [Shybka-mac-apple-silicon.dmg](https://github.com/bygatodev/shybka/releases/latest/download/Shybka-mac-apple-silicon.dmg) | Drag Shybka to Applications, then see below |
| Mac, Intel | [Shybka-mac-intel.dmg](https://github.com/bygatodev/shybka/releases/latest/download/Shybka-mac-intel.dmg) | The same |
| Android 8 and newer | [Shybka.apk](https://github.com/bygatodev/shybka/releases/latest/download/Shybka.apk) | Open the file and allow the installation |
| Shybka CAD for Android | [Shybka-CAD.apk](https://github.com/bygatodev/shybka/releases/latest/download/Shybka-CAD.apk) | A separate app for STEP, IGES, SLDPRT and other CAD formats, about 195 MB. Installs next to the regular one |
| iPhone, iPad (iOS 14 and newer) | [Shybka.ipa](https://github.com/bygatodev/shybka/releases/latest/download/Shybka.ipa) | Install with AltStore, SideStore or Sideloadly, see below |

The program is not signed with paid certificates yet, so each system is careful in its own way:

- **Windows:** SmartScreen may show a warning.
- **Mac:** the first launch is blocked. Open System Settings, Privacy & Security, scroll down and press **Open Anyway**. This is needed once.
- **iPhone, iPad:** Apple does not let you install the file directly. AltStore, SideStore or Sideloadly signs it with your own Apple ID. With a free Apple ID the app works for 7 days and then has to be refreshed.

If you would rather not trust a ready-made file, build it from source as described below.

What differs between systems: CAD formats work on Windows, Linux and Mac. On Android a separate app, Shybka CAD, reads them; iPhone and iPad do not have them yet. Automatic updates and Explorer repair are for Windows only.

## Updates and privacy

On Windows, once a day the program asks GitHub whether there is a new version. This is its only connection to the internet, and the other versions make none: nothing about you or your models is sent. You can turn the check off in settings. A downloaded installer runs only if its signature is valid.

## Formats

- **3D printing and meshes:** STL, 3MF (including Bambu Studio, OrcaSlicer and PrusaSlicer projects), OBJ, PLY, OFF, AMF, GLB, glTF
- **CAD:** STEP, IGES, FreeCAD, Rhino 3DM, Fusion 360 F3D/F3Z, SolidWorks SLDPRT/SLDASM, Inventor IPT, CATIA CATPart, NX PRT, Solid Edge, Alibre, ACIS SAT, eDrawings, Creo View, Parasolid X_T, IronCAD ICS, OpenUSD
- **3D graphics:** FBX, DAE, 3DS, Blender, LightWave, X, X3D, VRML, IFC, DXF and more

The full list is in `crates/core/src/formats.rs`.

Not supported: SolidWorks, Inventor and NX assemblies whose parts are in separate files, Parasolid X_T, and Creo parts.

## Controls

| Action | How |
| --- | --- |
| Rotate | Left or right mouse button |
| Pan | Middle button, or Shift + drag |
| Zoom | Wheel, towards the cursor |
| Zoom to a spot / fit the whole model | Double-click |
| Place the rotation centre by hand | R |
| Next or previous file in the folder | → ← |
| Fit to window / starting view | F / H |
| Edges, faces, wireframe, translucent | E |
| Standard view | Click a face, edge or corner of the view cube |
| Section / ruler | X / M |
| Open in your favourite or last used program | P |
| Save as / copy a snapshot | Ctrl+S / Ctrl+C |
| Model colours or all grey | C |
| Open / reload file / full screen | O / F5 / F11 |
| Larger or smaller buttons and text / normal size | Ctrl+plus, Ctrl+minus / Ctrl+0 |
| This list inside the program | F1 |

If you are used to moving the model with the left button, choose **Mouse: Swapped** in settings. On a Mac use Cmd instead of Ctrl.

On a phone or tablet one finger rotates, two fingers move, a pinch zooms, and a double tap zooms to a spot. One and two fingers can be swapped in settings.

## Build

You need Rust (rustup.rs), CMake and a C++ compiler (Visual Studio Build Tools).

    cargo build --profile dist --workspace

The first build can take half an hour and needs about 8 GB of memory. The result is in `target/dist`: `shybka.exe`, `shybka_cad.dll` (CAD formats) and `shybka_thumb.dll` (Explorer previews).

For the installer you also need NSIS:

    makensis installer/shybka.nsi
    cd crates/setup
    cargo build --release

The result is `crates/setup/target/release/shybka-setup.exe`.

Other systems have their own scripts; each lists what it needs at the top of the file:

| System | Command |
| --- | --- |
| Linux | `linux/build.sh` |
| Mac | `mac/build.sh aarch64` or `mac/build.sh x86_64` |
| Android | `android/build.sh` |
| iPhone, iPad | `ios/build.sh` (on a Mac) |

Without a Mac, the `Apple` workflow in GitHub Actions builds both Apple versions.

## Code

| Folder | What is inside |
| --- | --- |
| `src` | The program: interface, camera, drawing, icons, slicers, the Slicer group (`slicebar.rs`), recent files, "What's new" (`news.rs`) |
| `crates/core` | Mesh readers, analysis, ruler, thumbnails |
| `crates/cad` | CAD formats, loaded only when needed |
| `crates/thumb` | Explorer preview handler |
| `crates/fix` | Repair of Explorer previews |
| `crates/setup` | Installer window |
| `installer` | Installer package |
| `linux`, `mac`, `android`, `ios`, `apple` | Packages for the other systems. Phones use the same `src` with the touch interface from `phone.rs` |
| `vendor` | Assimp, and eframe changed to support older OpenGL and use less processor time (`CHANGES.md`) |

All interface text lives in `src/lang.rs`; a test checks that nothing is left untranslated. After changing the list of formats, run `cargo run -p shybka-core --example registry > installer/formats.nsh`.

## Licence

Copyright 2026 gato. Licensed under the [Apache License 2.0](LICENSE). If you redistribute Shybka or a modified version, keep the attribution in [NOTICE](NOTICE). Third-party licences are in [LICENSES.txt](LICENSES.txt).
