//! Збирає Assimp із `vendor/assimp` статично. Потрібен CMake.
use std::path::PathBuf;

fn main() {
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../..");
    let src = root.join("vendor/assimp");
    println!("cargo:rerun-if-changed=cpp/shim.cpp");
    println!("cargo:rerun-if-changed={}", src.join("code").display());
    println!("cargo:rerun-if-changed={}", src.join("include").display());
    let mesh = root.join("vendor/meshoptimizer");
    println!("cargo:rerun-if-changed={}", mesh.display());
    println!("cargo:rerun-if-env-changed=SHYBKA_ASSIMP_BUILD");
    let target = std::env::var("TARGET").unwrap();
    let msvc = target.contains("msvc");
    // Готову збірку можна вказати через SHYBKA_ASSIMP_BUILD_<target>.
    let key = format!("SHYBKA_ASSIMP_{}", target.replace('-', "_"));
    println!("cargo:rerun-if-env-changed={key}");
    let build = std::env::var(&key).map(PathBuf::from).unwrap_or_else(|_| {
        let mut c = cmake::Config::new(&src);
        c.profile("Release").build_target("assimp");
        for k in ["BUILD_SHARED_LIBS", "ASSIMP_BUILD_TESTS", "ASSIMP_INSTALL", "ASSIMP_WARNINGS_AS_ERRORS", "ASSIMP_BUILD_ASSIMP_TOOLS", "ASSIMP_INJECT_DEBUG_POSTFIX", "ASSIMP_BUILD_VRML_IMPORTER", "CMAKE_DISABLE_FIND_PACKAGE_Git"] { c.define(k, "OFF"); }
        for k in ["ASSIMP_NO_EXPORT", "ASSIMP_BUILD_ZLIB", "ASSIMP_BUILD_DRACO", "ASSIMP_BUILD_DRACO_STATIC"] { c.define(k, "ON"); }
        c.define("CMAKE_POLICY_VERSION_MINIMUM", "3.5");
        if target.contains("android") {
            let ndk = PathBuf::from(std::env::var("ANDROID_NDK_ROOT").expect("Вкажіть теку NDK у ANDROID_NDK_ROOT"));
            c.define("CMAKE_TOOLCHAIN_FILE", ndk.join("build/cmake/android.toolchain.cmake"));
            let abi = match target.split('-').next().unwrap() { "armv7" => "armeabi-v7a", "x86_64" => "x86_64", _ => "arm64-v8a" };
            c.define("ANDROID_ABI", abi).define("ANDROID_PLATFORM", "android-26").define("ANDROID_STL", "c++_static");
            c.no_default_flags(true);
        }
        if target.contains("windows-gnu") {
            c.define("CMAKE_C_COMPILER", "x86_64-w64-mingw32-gcc-posix").define("CMAKE_CXX_COMPILER", "x86_64-w64-mingw32-g++-posix");
        }
        c.build().join("build")
    });
    let mut cc = cc::Build::new();
    cc.cpp(true).std("c++17").file("cpp/shim.cpp").include(src.join("include")).include(build.join("include")).warnings(false);
    if target.contains("windows-gnu") { cc.compiler("x86_64-w64-mingw32-g++-posix").cpp_link_stdlib(None); }
    if msvc { cc.flag("/EHsc"); }
    // Стандартна бібліотека C++ входить у саму програму, окремого файлу в APK немає.
    let android = target.contains("android");
    if android { cc.cpp_link_stdlib(None); }
    // Розпакування meshopt у glTF: лише три потрібні файли з meshoptimizer.
    cc.define("NDEBUG", None).include(&mesh);
    for f in ["vertexcodec.cpp", "indexcodec.cpp", "vertexfilter.cpp", "allocator.cpp"] { cc.file(mesh.join(f)); }
    cc.compile("shybkashim");
    // Статичні бібліотеки: сама Assimp і все, що вона зібрала з собою.
    let mut libs = vec![];
    let mut stack = vec![build.clone()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() { stack.push(p) } else if p.extension().is_some_and(|x| x == "a" || x == "lib") { libs.push(p) }
        }
    }
    libs.sort_by_key(|p| !p.file_name().unwrap().to_string_lossy().contains("assimp"));
    for p in &libs {
        println!("cargo:rustc-link-search=native={}", p.parent().unwrap().display());
        let n = p.file_stem().unwrap().to_string_lossy().into_owned();
        println!("cargo:rustc-link-lib=static={}", if msvc { n.as_str() } else { n.strip_prefix("lib").unwrap_or(&n) });
    }
    if android { for l in ["c++_static", "c++abi"] { println!("cargo:rustc-link-lib={l}"); } }
    if target.contains("windows-gnu") {
        println!("cargo:rustc-link-lib=static=stdc++");
        println!("cargo:rustc-link-lib=static=winpthread");
        let dir = std::process::Command::new("x86_64-w64-mingw32-g++-posix").arg("-print-file-name=libstdc++.a").output().unwrap();
        println!("cargo:rustc-link-search=native={}", PathBuf::from(String::from_utf8_lossy(&dir.stdout).trim()).parent().unwrap().display());
        println!("cargo:rustc-link-search=native=/usr/x86_64-w64-mingw32/lib");
    }
}
