<p align="center"><img src="assets/logo.svg" width="128" alt=""></p>
<h1 align="center">Shybka</h1>
<p align="center">A fast, simple 3D model viewer for Windows.<br><a href="README.uk.md">Українською</a></p>
<p align="center"><a href="https://github.com/bygatodev/shybka/releases/latest/download/Shybka-setup.exe"><img src="docs/download.png" width="380" alt="Download Shybka for Windows"></a><br><a href="https://github.com/bygatodev/shybka/releases">What's new and all versions</a></p>

![Shybka with a model open](docs/main.png)

| Pick a filament, the rest turns see-through | Negative volumes, modifiers and supports |
| --- | --- |
| ![](docs/filaments.png) | ![](docs/helpers.png) |
| **Section plane with a filled cut** | **Ruler that snaps to holes, edges and faces** |
| ![](docs/section.png) | ![](docs/measure.png) |

*Shybka* (шибка, "SHIB-ka") is Ukrainian for a windowpane: open a file and look through.

The interface is in English and Ukrainian. It follows the Windows language and can be switched in settings.

## What it does

- Opens 67 file types, from STL, 3MF and OBJ to STEP, IGES and FBX
- Shows model previews instead of file icons in Windows Explorer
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

Download `Shybka-setup.exe` from the [latest release](https://github.com/bygatodev/shybka/releases/latest) and run it. Administrator rights are not needed.

The program is not signed yet, so Windows SmartScreen may show a warning. If you would rather not trust a ready-made file, build it from source as described below.

## Updates and privacy

Once a day the program asks GitHub whether there is a new version. This is its only connection to the internet: nothing about you or your models is sent. You can turn the check off in settings. A downloaded installer runs only if its signature is valid.

## Formats

- **3D printing and meshes:** STL, 3MF (including Bambu Studio, OrcaSlicer and PrusaSlicer projects), OBJ, PLY, OFF, AMF, GLB, glTF
- **CAD:** STEP, IGES, FreeCAD, Rhino 3DM, Fusion 360 F3D, SolidWorks SLDPRT, Inventor IPT, CATIA CATPart, NX PRT, Solid Edge, Alibre, ACIS SAT, eDrawings, Creo View, OpenUSD
- **3D graphics:** FBX, DAE, 3DS, Blender, LightWave, X, X3D, VRML, IFC, DXF and more

The full list is in `crates/core/src/formats.rs`.

Not supported: SolidWorks, Inventor and NX assemblies whose parts are in separate files, Parasolid X_T, and Creo parts.

## Controls

| Action | How |
| --- | --- |
| Rotate | Left or right mouse button |
| Pan | Middle button, or Shift + drag |
| Zoom | Wheel, towards the cursor |
| Set the rotation centre | Double-click the model |
| Next or previous file in the folder | → ← |
| Fit to window / starting view | F / H |
| Edges, faces, wireframe, translucent | E |
| Standard view | Click a face, edge or corner of the view cube |
| Section / ruler | X / M |
| Open in your favourite or last used program | P |
| Save as / copy a snapshot | Ctrl+S / Ctrl+C |
| Model colours or all grey | C |
| Open / reload file / full screen | O / F5 / F11 |

## Build

You need Rust (rustup.rs), CMake and a C++ compiler (Visual Studio Build Tools).

    cargo build --profile dist --workspace

The first build can take half an hour and needs about 8 GB of memory. The result is in `target/dist`: `shybka.exe`, `shybka_cad.dll` (CAD formats) and `shybka_thumb.dll` (Explorer previews).

For the installer you also need NSIS:

    makensis installer/shybka.nsi
    cd crates/setup
    cargo build --release

The result is `crates/setup/target/release/shybka-setup.exe`.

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
| `vendor` | Assimp, and eframe changed to support older OpenGL |

All interface text lives in `src/lang.rs`; a test checks that nothing is left untranslated. After changing the list of formats, run `cargo run -p shybka-core --example registry > installer/formats.nsh`.

## Licence

Copyright 2026 gato. Licensed under the [Apache License 2.0](LICENSE). If you redistribute Shybka or a modified version, keep the attribution in [NOTICE](NOTICE). Third-party licences are in [LICENSES.txt](LICENSES.txt).
