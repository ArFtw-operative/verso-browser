"""Headed Servo tabs, independent document heartbeats, full process-tree memory. Requires psutil."""
import argparse
import collections
import http.server
import json
import os
import pathlib
import platform
import statistics
import subprocess
import tempfile
import threading
import time
import urllib.parse
import psutil

def measure(executable, count, seconds=30):
    beats = collections.defaultdict(dict)
    graphics = []
    lock = threading.Lock()
    class Fixture(http.server.BaseHTTPRequestHandler):
        def log_message(self, *args): pass
        def do_GET(self):
            route = urllib.parse.urlsplit(self.path)
            params = urllib.parse.parse_qs(route.query)
            now = time.monotonic()
            if route.path == "/pulse":
                with lock:
                    beats[int(params["id"][0])][int(params["n"][0])] = now
                body, mime = b"ok", "text/plain"
            elif route.path == "/gpu":
                with lock: graphics.append(params)
                body, mime = b"ok", "text/plain"
            elif route.path == "/tab":
                index = int(params["id"][0])
                spawn = ""
                if index == 0:
                    spawn = f"setTimeout(()=>{{for(let i=1;i<{count};++i)window.open('/tab?id='+i,'_blank')}},800);"
                script = """
                let n=0;
                function tick(){n++; document.querySelector('output').textContent=n;
                  fetch('/pulse?id=INDEX&n='+n).catch(()=>{});}
                tick();setInterval(tick,500);
                if(INDEX===0){let gl=document.createElement('canvas').getContext('webgl');
                  if(gl){let dbg=gl.getExtension('WEBGL_debug_renderer_info');
                  fetch('/gpu?renderer='+encodeURIComponent(gl.getParameter(dbg?dbg.UNMASKED_RENDERER_WEBGL:gl.RENDERER)));}}
                """.replace("INDEX", str(index)) + spawn
                body=(f"<!doctype html><title>Verso fixture {index}</title><h1>Reading {index}</h1>"
                      "<p>A lightweight article with a continuously updated counter.</p>"
                      f"<output></output><script>{script}</script>").encode()
                mime="text/html"
            else:
                self.send_error(404)
                return
            self.send_response(200)
            self.send_header("Content-Type", mime)
            self.send_header("Content-Length",str(len(body)))
            self.end_headers()
            self.wfile.write(body)
    httpd=http.server.ThreadingHTTPServer(("127.0.0.1",0),Fixture)
    threading.Thread(target=httpd.serve_forever,daemon=True).start()
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as profile:
        proc=subprocess.Popen([str(executable),"open",f"http://127.0.0.1:{httpd.server_port}/tab?id=0"],
                              env={**os.environ,"VERSO_PROFILE":profile},stdout=subprocess.PIPE,stderr=subprocess.PIPE)
        root=psutil.Process(proc.pid)
        try:
            deadline=time.monotonic()+20
            while time.monotonic()<deadline and len(beats)<count and proc.poll() is None: time.sleep(.2)
            if proc.poll() is not None:
                raise RuntimeError(proc.communicate()[1].decode(errors="replace")[-2400:])
            start=time.monotonic()
            samples=[]
            for i in range(seconds):
                time.sleep(1)
                processes=[root]+root.children(recursive=True)
                memory=[]
                for p in processes:
                    try: memory.append(p.memory_info())
                    except psutil.NoSuchProcess: pass
                samples.append({"s":round(time.monotonic()-start,2),
                    "working_set_mb":round(sum(m.rss for m in memory)/1e6,2),
                    "private_mb":round(sum(m.private for m in memory)/1e6,2),"process_count":len(memory)})
            end=time.monotonic()
            with lock:
                per_tab={}
                for i in range(count):
                    ts=sorted(t for t in beats[i].values() if start<=t<=end)
                    points=[start,*ts,end]
                    per_tab[i]={"ticks":len(ts),"max_gap_s":round(max(b-a for a,b in zip(points,points[1:])),2)}
            active=all(v["ticks"]>=seconds//2 and v["max_gap_s"]<=3 for v in per_tab.values())
            peak=max(v["working_set_mb"] for v in samples)
            return {"requested_tabs":count,"all_tabs_active":active,"peak_working_set_mb":peak,
                    "median_working_set_mb":statistics.median(v["working_set_mb"] for v in samples),
                    "peak_private_mb":max(v["private_mb"] for v in samples),"target_mb":500 if count==5 else 900,
                    "passes":active and peak < (500 if count==5 else 900),"tabs":per_tab,"graphics":graphics,"samples":samples}
        finally:
            try: children=root.children(recursive=True)
            except psutil.NoSuchProcess: children=[]
            for p in reversed(children):
                try:p.kill()
                except psutil.NoSuchProcess:pass
            if proc.poll() is None:proc.kill()
            proc.wait()
            httpd.shutdown()
            httpd.server_close()

if __name__=="__main__":
    parser=argparse.ArgumentParser()
    parser.add_argument("exe",type=pathlib.Path);parser.add_argument("report",type=pathlib.Path)
    parser.add_argument("--seconds",type=int,default=30);parser.add_argument("--tabs",type=int,nargs="+",default=[5,10])
    args=parser.parse_args()
    data={"platform":platform.platform(),"metric":"Sum of process-tree resident working sets in decimal MB; shared pages can be counted more than once.","runs":[]}
    for count in args.tabs:
        result=measure(args.exe.resolve(),count,args.seconds)
        data["runs"].append(result)
        args.report.write_text(json.dumps(data,indent=2))
        print({k:result[k] for k in ("requested_tabs","all_tabs_active","peak_working_set_mb","peak_private_mb","passes")},flush=True)

