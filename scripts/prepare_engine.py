"""Prepare the pinned Servo checkout and surfman crate for a source-built Windows renderer."""
import hashlib
import pathlib
import shutil
import subprocess
import sys
import tarfile
import tempfile
import urllib.request

REV="d3c09dcb1e33f1106af961a2bb2e9db953b1edf8"
CHECKSUM="7fe194717def845ecb64e7aeda3e2108c4b3b1584a01aa6e545e702cedca2a00"
def replace(path,needle,new):
    text=path.read_text(encoding="utf8")
    if text.count(needle)!=1:raise ValueError(f"Unexpected pinned source in {path.name}")
    path.write_text(text.replace(needle,new),encoding="utf8")
def prepare(root):
    if subprocess.check_output(["git","-C",root,"rev-parse","HEAD"],text=True).strip()!=REV:
        raise ValueError("Unexpected Servo revision")
    vendor=root/"verso-deps"
    vendor.mkdir(exist_ok=False)
    with tempfile.TemporaryDirectory() as tmp:
        archive=pathlib.Path(tmp)/"surfman.crate"
        urllib.request.urlretrieve("https://static.crates.io/crates/surfman/surfman-0.14.0.crate",archive)
        if hashlib.sha256(archive.read_bytes()).hexdigest()!=CHECKSUM:raise ValueError("Crate digest mismatch")
        with tarfile.open(archive) as f:f.extractall(vendor,filter="data")
    angle=vendor/"surfman-0.14.0/src/angle/device.rs"
    replace(angle,"if choose_this {","""// Hardware requests must never prefer the Basic Render Driver over an integrated GPU.
                let software = adapter_desc.Flags & dxgi::DXGI_ADAPTER_FLAG_SOFTWARE != 0;
                if choose_this && (d3d_driver_type == D3D_DRIVER_TYPE_WARP || !software) {""")
    # Try again with any hardware vendor after a vendor-specific search. No forced software fallback.
    a=angle.read_text(encoding="utf8")
    start=a.index("            // Fallback: Go with the first adapter.")
    end=a.index("\n        }\n    }",start)
    a=a[:start]+"""            if !matches!(vendor_preference, VendorPreference::None) {
                return Adapter::new(d3d_driver_type, VendorPreference::None);
            }
            Err(Error::NoAdapterFound)"""+a[end:]
    angle.write_text(a,encoding="utf8")
    replace(root/"Cargo.toml","[patch.crates-io]\n",'[patch.crates-io]\nsurfman = { path = "verso-deps/surfman-0.14.0" }\n')
    repo=pathlib.Path(__file__).resolve().parents[1]
    shutil.copyfile(repo/"ui/verso.ico",root/"resources/servo.ico")
    shutil.copyfile(repo/"ui/verso-64.png",root/"resources/servo_64.png")
    gui=root/"ports/servoshell/desktop/gui.rs"
    replace(gui,"        let font_definitions = configure_fonts();","""        let mut visuals = egui::Visuals::light();
        visuals.panel_fill = egui::Color32::from_rgb(244, 242, 236);
        visuals.window_fill = visuals.panel_fill;
        visuals.selection.bg_fill = egui::Color32::from_rgb(67, 106, 83);
        context.egui_ctx.set_visuals(visuals);
        let font_definitions = configure_fonts();""")
    replace(gui,"// A simple Tab header strip","// Workspace tab strip")
    replace(gui,"                                    for (id, webview) in window.webviews().into_iter() {","""                                    ui.strong("Verso");
                                    ui.separator();
                                    for (id, webview) in window.webviews().into_iter() {""")
if __name__=="__main__":prepare(pathlib.Path(sys.argv[1]).resolve())

