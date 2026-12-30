"""Apply project metadata and the project icon to staged, unsigned PE files."""
import ctypes as C
from ctypes import wintypes as W
from pathlib import Path
import struct
import sys

def wide(s): return (s+"\0").encode("utf-16-le")
def align(b): return b + b"\0"*(-len(b)%4)
def node(key, value=b"", children=(), text=False):
    buf=align(b"\0"*6+wide(key))+value
    for child in children: buf=align(buf)+child
    return struct.pack("<HHH",len(buf),len(value)//(2 if text else 1),int(text))+buf[6:]

def version(name, renderer):
    fields={"CompanyName":"ArFtw-operative","FileDescription":name,"ProductName":"Verso Browser",
            "InternalName":"verso-renderer" if renderer else "verso-browser",
            "OriginalFilename":"verso-renderer.exe" if renderer else "verso-browser.exe",
            "ProductVersion":"0.1.0","FileVersion":"0.9.0" if renderer else "0.1.0",
            "LegalCopyright":"Servo contributors; Verso Browser packaging by ArFtw-operative" if renderer else "ArFtw-operative"}
    table=node("040904B0",children=[node(k,wide(v),text=True) for k,v in fields.items()],text=True)
    var=node("Translation",struct.pack("<HH",0x409,1200))
    fixed=struct.pack("<13I",0xFEEF04BD,0x10000,9 if renderer else 1,0,1,0,0x3f,0,0x40004,1,0,0,0)
    return node("VS_VERSION_INFO",fixed,[node("StringFileInfo",children=[table],text=True),node("VarFileInfo",children=[var],text=True)])

def apply(exe, icon, renderer):
    lib=C.WinDLL("kernel32",use_last_error=True)
    begin=lib.BeginUpdateResourceW;begin.argtypes=[W.LPCWSTR,W.BOOL];begin.restype=W.HANDLE
    update=lib.UpdateResourceW;update.argtypes=[W.HANDLE,C.c_void_p,C.c_void_p,W.WORD,C.c_void_p,W.DWORD];update.restype=W.BOOL
    end=lib.EndUpdateResourceW;end.argtypes=[W.HANDLE,W.BOOL];end.restype=W.BOOL
    # Reuse existing language IDs so Explorer cannot select a stale translation.
    load=lib.LoadLibraryExW;load.argtypes=[W.LPCWSTR,W.HANDLE,W.DWORD];load.restype=W.HMODULE
    mod=load(str(exe),None,2)
    if not mod:raise C.WinError(C.get_last_error())
    cbtype=C.WINFUNCTYPE(W.BOOL,W.HMODULE,C.c_void_p,C.c_void_p,W.WORD,C.c_ssize_t)
    enum=lib.EnumResourceLanguagesW;enum.argtypes=[W.HMODULE,C.c_void_p,C.c_void_p,cbtype,C.c_ssize_t]
    langs=set()
    cb=cbtype(lambda m,t,n,lang,p: (langs.add(lang),True)[1])
    enum(mod,16,1,cb,0)
    lib.FreeLibrary.argtypes=[W.HMODULE];lib.FreeLibrary(mod)
    handle=begin(str(exe),False)
    if not handle:raise C.WinError(C.get_last_error())
    def put(kind,idx,lang,blob):
        if not update(handle,kind,idx,lang,C.create_string_buffer(blob),len(blob)):raise C.WinError(C.get_last_error())
    try:
        for locale in langs or {1033}:put(16,1,locale,version("Verso Browser" if not renderer else "Verso Browser (Servo)",renderer))
        data=icon.read_bytes();count=struct.unpack_from("<H",data,4)[0];group=data[:6]
        for i in range(count):
            entry=data[6+16*i:22+16*i];size,offset=struct.unpack_from("<II",entry,8)
            put(3,i+1,1033,data[offset:offset+size]);group+=entry[:12]+struct.pack("<H",i+1)
        put(14,1,1033,group)
    except BaseException:
        end(handle,True)
        raise
    if not end(handle,False):raise C.WinError(C.get_last_error())

if __name__=="__main__":
    stage=Path(sys.argv[1]).resolve()
    icon=Path(__file__).resolve().parents[1]/"ui"/"verso.ico"
    apply(stage/"verso-browser.exe",icon,False)
    original=stage/"engine"/"servoshell.exe"
    renderer=original.with_name("verso-renderer.exe")
    original.replace(renderer)
    apply(renderer,icon,True)

