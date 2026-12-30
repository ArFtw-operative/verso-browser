"""Build a per-user x64 MSI from the staged application with WiX 3.14.1."""
from pathlib import Path
import hashlib
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET
import uuid

NS="http://schemas.microsoft.com/wix/2006/wi"
ET.register_namespace("",NS)
def tag(p,kind,**attrs):return ET.SubElement(p,"{"+NS+"}"+kind,attrs)
def ident(text):return "v"+hashlib.sha256(text.encode()).hexdigest()[:30]
def guid(text):return str(uuid.uuid5(uuid.NAMESPACE_URL,"https://github.com/ArFtw-operative/verso-browser/"+text))

def build(stage,wix,out):
    root=ET.Element("{"+NS+"}Wix")
    prod=tag(root,"Product",Id="*",Name="Verso Browser",Language="1033",Version="0.1.0",Manufacturer="ArFtw-operative",UpgradeCode=guid("installer"))
    tag(prod,"Package",InstallerVersion="500",Compressed="yes",InstallScope="perUser",Platform="x64")
    tag(prod,"MajorUpgrade",DowngradeErrorMessage="A newer version of Verso Browser is installed.")
    tag(prod,"MediaTemplate",EmbedCab="yes",CompressionLevel="medium")
    target=tag(prod,"Directory",Id="TARGETDIR",Name="SourceDir")
    local=tag(target,"Directory",Id="LocalAppDataFolder")
    programs=tag(local,"Directory",Id="UserProgramsDir",Name="Programs")
    app=tag(programs,"Directory",Id="INSTALLDIR",Name="Verso Browser")
    menu=tag(target,"Directory",Id="ProgramMenuFolder")
    feature=tag(prod,"Feature",Id="Browser",Title="Verso Browser",Level="1")
    dirs={stage:app}
    for path in sorted(stage.rglob("*")):
        rel=path.relative_to(stage).as_posix()
        if path.is_dir():
            dirs[path]=tag(dirs[path.parent],"Directory",Id=ident("d"+rel),Name=path.name)
            continue
        cid=ident("c"+rel)
        comp=tag(dirs[path.parent],"Component",Id=cid,Guid=guid(rel),Win64="yes")
        tag(comp,"File",Id=ident("f"+rel),Name=path.name,Source=str(path),KeyPath="yes")
        tag(feature,"ComponentRef",Id=cid)
    comp=tag(menu,"Component",Id="ShortcutComponent",Guid=guid("shortcut"),Win64="yes")
    tag(comp,"Shortcut",Id="StartShortcut",Name="Verso Browser",Target="[INSTALLDIR]verso-browser.exe",WorkingDirectory="INSTALLDIR")
    tag(comp,"RegistryValue",Root="HKCU",Key="Software\\ArFtw-operative\\VersoBrowser",Name="Installed",Type="integer",Value="1",KeyPath="yes")
    tag(feature,"ComponentRef",Id="ShortcutComponent")
    with tempfile.TemporaryDirectory() as tmp:
        path=Path(tmp)/"product.wxs";obj=path.with_suffix(".wixobj")
        ET.ElementTree(root).write(path,encoding="utf-8",xml_declaration=True)
        subprocess.run([wix/"candle.exe","-nologo","-out",obj,path],check=True)
        subprocess.run([wix/"light.exe","-nologo","-sval","-spdb","-out",out,obj],check=True)
if __name__=="__main__":
    build(*(Path(s).resolve() for s in sys.argv[1:]))

