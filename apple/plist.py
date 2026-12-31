#!/usr/bin/env python3
"""Info.plist для Mac та iOS. Формати беремо з crates/core/src/formats.rs, тож окремого списку немає.
   plist.py mac|ios версія номер-збірки вихід"""
import plistlib, re, sys, pathlib

kind, ver, num, out = sys.argv[1:5]
src = (pathlib.Path(__file__).parent.parent / "crates/core/src/formats.rs").read_text()
groups = re.findall(r'\("[^"]+", (\w+), &\[([^\]]*)\]\)', src)
exts = [e for reader, l in groups if not (kind == "ios" and reader == "Cad") for e in re.findall(r'"([^"]+)"', l) if e != "ics"]  # .ics - ще й календар
assert "stl" in exts and "3mf" in exts and (kind == "ios" or "step" in exts)
# Типи, які система вже знає. Решту описуємо самі.
KNOWN = {"stl": "public.standard-tesselated-geometry-format", "obj": "public.geometry-definition-format", "ply": "public.polygon-file-format",
         "usd": "com.pixar.universal-scene-description", "usda": "com.pixar.universal-scene-description", "usdc": "com.pixar.universal-scene-description", "usdz": "com.pixar.universal-scene-description-mobile"}
own = [e for e in exts if e not in KNOWN]
uti = lambda e: "dev.bygato.shybka." + e.replace("_", "-")
p = {
    "CFBundleIdentifier": "dev.bygato.shybka", "CFBundleName": "Шибка", "CFBundleDisplayName": "Шибка", "CFBundleExecutable": "shybka",
    "CFBundlePackageType": "APPL", "CFBundleInfoDictionaryVersion": "6.0", "CFBundleShortVersionString": ver, "CFBundleVersion": num,
    "CFBundleDevelopmentRegion": "uk", "CFBundleLocalizations": ["uk", "en"],
    "UTImportedTypeDeclarations": [{"UTTypeIdentifier": uti(e), "UTTypeDescription": e.upper(), "UTTypeConformsTo": ["public.data", "public.3d-content"], "UTTypeTagSpecification": {"public.filename-extension": [e]}} for e in own],
    "CFBundleDocumentTypes": [{"CFBundleTypeName": "3D model", "CFBundleTypeRole": "Viewer", "LSHandlerRank": "Default" if e in ("stl", "3mf") else "Alternate", "LSItemContentTypes": [t]}
                              for e, t in list({t: (e, t) for e in exts for t in [KNOWN.get(e) or uti(e)]}.values())],
}
if kind == "mac":
    p |= {"CFBundleIconFile": "Shybka", "LSMinimumSystemVersion": "11.0", "NSHighResolutionCapable": True, "NSSupportsAutomaticGraphicsSwitching": True,
          "LSApplicationCategoryType": "public.app-category.graphics-design", "NSHumanReadableCopyright": "Apache-2.0"}
else:
    every = ["UIInterfaceOrientation" + s for s in ("Portrait", "PortraitUpsideDown", "LandscapeLeft", "LandscapeRight")]
    p |= {"LSRequiresIPhoneOS": True, "MinimumOSVersion": "14.0", "UIDeviceFamily": [1, 2], "UIRequiredDeviceCapabilities": ["arm64", "opengles-3"],
          "UILaunchScreen": {}, "UISupportedInterfaceOrientations": every, "UISupportedInterfaceOrientations~ipad": every, "LSSupportsOpeningDocumentsInPlace": False,
          "CADisableMinimumFrameDurationOnPhone": True, "NSPhotoLibraryAddUsageDescription": "Щоб зберегти скріншот моделі у Фото", "ITSAppUsesNonExemptEncryption": False,
          "UIApplicationSceneManifest": {"UIApplicationSupportsMultipleScenes": False, "UISceneConfigurations": {"UIWindowSceneSessionRoleApplication": [{"UISceneConfigurationName": "Main", "UISceneDelegateClassName": "Scene"}]}}}
plistlib.dump(p, open(out, "wb"))
