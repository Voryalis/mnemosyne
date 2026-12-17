"""Black-box test of the PR 13 artifact. Only disposable displays and synthetic data."""
from contextlib import contextmanager
import base64, hashlib, io, json, os, selectors, subprocess, tempfile, time
from pathlib import Path
import numpy as np
from PIL import Image, ImageGrab

ROOT=Path.cwd()
BUNDLE=ROOT/os.environ["PREVIEW"]
OUT=ROOT/"evidence"
MODE=os.environ["MODE"]
X11=MODE=="x11"
HOME=Path(tempfile.mkdtemp(prefix="reader-"))
ENV=dict(PATH=os.environ["PATH"], HOME=str(HOME), XDG_STATE_HOME=str(HOME/"state"),
         XDG_RUNTIME_DIR=str(HOME), XDG_CACHE_HOME=str(HOME/"cache"), LANG="C.UTF-8",
         WINIT_X11_SCALE_FACTOR="1")
W,H=1060,1450
APP=None
WIN=None
LOG=HOME/"requests"
checks=[]

def run(*args,timeout=6):
    return subprocess.check_output(list(map(str,args)),env=ENV,timeout=timeout)
def wait_for(fn,name,seconds=15):
    until=time.monotonic()+seconds
    while time.monotonic()<until:
        value=fn()
        if value: return value
        time.sleep(.12)
    raise RuntimeError("waiting for "+name)
def record(msg):
    checks.append(msg)
    print("CHECK",msg,flush=True)
@contextmanager
def process(args,**kw):
    p=subprocess.Popen(args,env=ENV,**kw)
    try: yield p
    finally:
        if p.poll() is None:
            p.terminate()
            try: p.wait(timeout=6)
            except subprocess.TimeoutExpired:
                p.kill()
                p.wait()

@contextmanager
def display():
    if X11:
        with process(["Xvfb","-displayfd","1","-screen","0","1400x1650x24","-nolisten","tcp","-noreset","-dpi","96"],stdout=subprocess.PIPE) as p:
            with selectors.DefaultSelector() as selector:
                selector.register(p.stdout,selectors.EVENT_READ)
                assert selector.select(55),"Xvfb startup"
                num=p.stdout.readline().decode().strip()
            assert num.isdecimal()
            ENV["DISPLAY"]=":"+num
            yield
    else:
        config=HOME/"sway.conf"
        config.write_text(f"xwayland disable\ndefault_border none\noutput * mode {W}x{H}\nseat * hide_cursor 100\n")
        ENV.update(WLR_BACKENDS="headless",WLR_RENDERER="pixman",WLR_LIBINPUT_NO_DEVICES="1",WLR_HEADLESS_OUTPUTS="1")
        with process(["sway","-c",config]) as p:
            ENV["WAYLAND_DISPLAY"]=wait_for(lambda:next((s.name for s in HOME.glob("wayland-*") if s.is_socket()),None),"Wayland",45)
            ENV["SWAYSOCK"]=wait_for(lambda:next((str(s) for s in HOME.glob("sway-ipc*.sock") if s.is_socket()),None),"Sway")
            time.sleep(.8)
            print("SWAY",run("swaymsg","-r","-t","get_version"))
            # Keep keyboard focus while copying. A short-lived wtype client
            # alone removes the last keyboard immediately after each keystroke.
            with process(["wtype","-s","260000"]) as keyboard:
                time.sleep(.6)
                assert keyboard.poll() is None
                yield
def visible():
    assert APP.poll() is None, "Desktop exited"
    if X11:
        try: return run("xdotool","search","--onlyvisible","--pid",APP.pid).decode().splitlines()[0]
        except (IndexError,subprocess.CalledProcessError):return None
    def visit(node):
        if node.get("pid")==APP.pid and node.get("visible",True): return node["id"]
        return next((v for child in node.get("nodes",[])+node.get("floating_nodes",[]) if (v:=visit(child))),None)
    return visit(json.loads(run("swaymsg","-t","get_tree","-r")))
def snap():
    if X11:
        vals=dict(l.split("=",1) for l in run("xdotool","getwindowgeometry","--shell",WIN).decode().splitlines() if "=" in l)
        x,y,w,h=[int(vals[k]) for k in ("X","Y","WIDTH","HEIGHT")]
        return ImageGrab.grab(bbox=(x,y,x+w,y+h),xdisplay=ENV["DISPLAY"]).convert("RGB")
    return Image.open(io.BytesIO(run("grim","-t","ppm","-"))).convert("RGB")

def capture(name,img=None,inline=False):
    im=img or snap()
    im.save(OUT/(name+".png"))
    if inline:
        # Diagnostic frames only contain the synthetic desktop.
        im=im.crop((0,0,im.width,min(im.height,950)))
        b=io.BytesIO()
        im.convert("P",palette=Image.ADAPTIVE,colors=64).save(b,"PNG",optimize=True)
        s=base64.b64encode(b.getvalue()).decode()
        for i in range(0,len(s),4096):print("FRAME",name,i,s[i:i+4096])
    return im

def key(mod,k):
    if X11: run("xdotool","key","--clearmodifiers",mod+"+"+k)
    else: run("wtype","-s",350,"-M",mod,"-s",60,"-k",k,"-s",60,"-m",mod,"-s",80)
    time.sleep(.25)
class TestMouse:
    """Bind the virtual mouse protocol on the private headless Sway compositor."""
    def __init__(self):
        import socket,struct
        self.sock=socket.socket(socket.AF_UNIX)
        self.sock.settimeout(4)
        endpoint=HOME/ENV["WAYLAND_DISPLAY"]
        assert endpoint.parent==HOME and endpoint.is_socket()
        self.sock.connect(str(endpoint))
        self.wire=lambda *v:struct.pack("<"+"I"*len(v),*v)
        self.send(1,1,2)   # wl_display.get_registry
        self.send(1,0,3)   # wl_display.sync
        def recv(n):
            data=b""
            while len(data)<n:
                r=self.sock.recv(n-len(data))
                if not r:raise RuntimeError("private Sway socket closed")
                data+=r
            return data
        interface=b"zwlr_virtual_pointer_manager_v1\0"
        manager=None
        while True:
            obj,op,size=struct.unpack("<IHH",recv(8))
            payload=recv(size-8)
            if obj==3:break
            if obj==2 and op==0:
                name,length=struct.unpack("<II",payload[:8])
                if payload[8:8+length]==interface:manager=name
        assert manager is not None
        padded=interface+b"\0"*((-len(interface))%4)
        arg=self.wire(manager,len(interface))+padded+self.wire(1,4)
        self.sock.sendall(self.wire(2,(8+len(arg))<<16)+arg)
        self.send(4,0,0,5)
        time.sleep(.42)
        self.move(30,20)
    def send(self,obj,op,*data):
        self.sock.sendall(self.wire(obj,((len(data)+2)*4<<16)|op,*data))
    def frame(self,op,*args):
        self.send(5,op,int(time.monotonic()*1000)&0xffffffff,*args)
        self.send(5,4)
        time.sleep(.085)
    def move(self,x,y):
        self.frame(1,x,y,W,H)
    def click(self,x,y):
        self.move(x,y)
        self.frame(2,0x110,1)
        self.frame(2,0x110,0)
        self.move(28,20)

MOUSE=None
def click(point):
    x,y=map(int,point[:2])
    if X11:
        run("xdotool","mousemove","--window",WIN,x,y,"sleep",".09","click",1,"mousemove","--window",WIN,28,20)
    else:
        MOUSE.click(x,y)
    time.sleep(.32)

def buttons(img):
    # Aqua buttons have two long horizontal strokes 28 px apart.
    pixels=np.array(img.convert("L"),dtype="int16")
    mask=(pixels>=60)&(pixels<202)
    edges=np.diff(np.pad(mask.astype("int8"),((0,0),(1,1))),axis=1)
    sides={}
    ys,left=np.where(edges==1)
    for y,a,b in zip(ys,left,np.where(edges==-1)[1]):
        if a>=175 and 24<=b-a<=225 and 50<y<img.height-32:
            sides.setdefault(int(y),[]).append((int(a),int(b)))
    found=[]
    for y,pairs in sides.items():
        for a,b in pairs:
            if any(abs(u-a)<=5 and abs(v-b)<=5 for h in range(27,30) for u,v in sides.get(y+h,())):
                x=(a+b)//2
                if not any(abs(cx-x)<5 and abs(cy-y-14)<35 for cx,cy,w in found):
                    found.append((x,y+14,b-a))
    return sorted(found,key=lambda p:(p[1],p[0]))
def groups(img):
    rows=[]
    for b in buttons(img):
        if not rows or abs(rows[-1][0][1]-b[1])>4:rows.append([])
        rows[-1].append(b)
    return [sorted(r) for r in rows]
def screen(name,ready,save=False):
    def load():
        assert APP.poll() is None
        img=snap()
        rows=groups(img)
        if ready(rows):
            print("SCREEN",name,rows)
            if save:capture(name,img,inline=name in ("unicode-continuation","blank-pdf"))
            return rows
    return wait_for(load,name,7)
def receipt():
    return LOG.read_text().splitlines() if LOG.exists() else []
def clipboard():
    try:
        raw=run("xclip","-selection","clipboard","-out","-target","UTF8_STRING",timeout=2) if X11 else run("wl-paste","--no-newline",timeout=2)
        return raw.decode("utf-8")
    except (subprocess.CalledProcessError,subprocess.TimeoutExpired):
        return None
def check_copy(point,expected,label):
    click(point)
    actual=wait_for(clipboard,label+" clipboard",4)
    if actual!=expected:
        print("MISMATCH",label,len(actual),repr(actual[:76]),repr(actual[-46:]),len(expected),repr(expected[-46:]))
    assert actual==expected,label
    record(f"{label} exact clipboard {len(actual)} characters")
def usage(pid):
    parts=Path(f"/proc/{pid}/stat").read_text().rsplit(")",1)[1].split()
    rss=int(next(l.split()[1] for l in Path(f"/proc/{pid}/status").read_text().splitlines() if l.startswith("VmRSS:")))
    return (time.monotonic(),int(parts[11])+int(parts[12]),rss)
def sample_loaded(java):
    before=[usage(pid) for pid in (APP.pid,java)]
    time.sleep(10)
    after=[usage(pid) for pid in (APP.pid,java)]
    readings={}
    for role,old,new in zip(("reader","backend"),before,after):
        readings[role]=dict(rss_kib=new[2],seconds=round(new[0]-old[0],3),
                          cpu_pct=round(100*(new[1]-old[1])/os.sysconf("SC_CLK_TCK")/(new[0]-old[0]),2))
    print("LOADED",json.dumps(readings))
    (OUT/"loaded.json").write_text(json.dumps(readings,indent=2))

def close():
    if X11:
        # Send the window manager's ordinary close request in the private X server.
        import ctypes as c
        x=c.CDLL("libX11.so.6")
        x.XOpenDisplay.restype=c.c_void_p
        srv=c.c_void_p(x.XOpenDisplay(ENV["DISPLAY"].encode()))
        x.XInternAtom.restype=c.c_ulong
        ev=(c.c_long*24)()
        ev[0]=33
        ev[3]=srv.value
        ev[4]=int(WIN)
        ev[5]=x.XInternAtom(srv,b"WM_PROTOCOLS",0)
        ev[6]=32
        ev[7]=x.XInternAtom(srv,b"WM_DELETE_WINDOW",0)
        assert x.XSendEvent(srv,c.c_ulong(int(WIN)),0,0,c.byref(ev))
        x.XSync(srv,0)
        x.XCloseDisplay(srv)
    else:
        run("swaymsg","[pid="+str(APP.pid)+"] kill")
    assert APP.wait(timeout=12)==0

def test_reader():
    global APP,WIN
    config=HOME/"state/mnemosyne-preview/cc9340f/mnemosyne-desktop/settings.json"
    config.parent.mkdir(parents=True,mode=0o700,exist_ok=True)
    config.write_text(json.dumps(dict(jar=str(ROOT/"offline.jar"),groups="42",user="",proxy="",theme="aqua-graphite")))
    config.chmod(0o600)
    launch=time.monotonic()
    with process([BUNDLE/"test.sh","--launch","--display-backend",MODE],cwd=HOME) as app:
        APP=app
        WIN=wait_for(visible,"visible reader",25)
        print("MAP_MS",round(1000*(time.monotonic()-launch)))
        if X11:
            run("xdotool","windowsize",WIN,W,H,"windowfocus",WIN)
        time.sleep(1)
        try:
            assert snap().size==(W,H)
            key("alt","b")
            marker=HOME/"started"
            wait_for(lambda:marker.is_file() and marker.stat().st_size,"Java read-only session",25)
            java=int(marker.read_text())
            time.sleep(.8)
            for _ in range(5):
                key("alt","r")
                time.sleep(.4)
                if receipt():break
            wait_for(lambda:any(x.endswith("/groups/42") for x in receipt()),"discovery")
            time.sleep(.5)
            capture("overview")
            key("ctrl","f")
            if X11:
                run("xdotool","type","--delay",60,"transport")
                run("xdotool","key","Return")
            else:
                run("wtype","-s",360,"-d",50,"transport","-s",120,"-k","Return","-s",100)
            wait_for(lambda:any("items/top?" in x for x in receipt()),"search",6)
            time.sleep(.4)
            right=lambda r:[b for row in r for b in row if b[0]>845 and b[1]>245]
            rows=screen("search",lambda r:len(right(r))==1,True)
            click(right(rows)[0])
            detail=lambda r:next((row for row in r if len(row)==5),None)
            controls=detail(screen("reference",detail,True))
            record("search via Ctrl+F and open selected reference")
            click(controls[3])
            nav=lambda r:[row for row in r if row[0][0]<370]
            rows=nav(screen("bibtex",lambda r:len(nav(r))>=2,True))
            bib="@book{test,\n title={北京 | Bakı},\n note={"+"M"*5000+"}\n}\n"
            check_copy(rows[1][0],bib,"full BibTeX")
            assert any("format=bibtex" in x for x in receipt())
            click(rows[0][0])
            click(detail(screen("detail-return",detail))[0])
            def file_rows():
                return screen("attachments",lambda r:len(right(r))==8,True)
            files=file_rows()
            record("eight stored attachments")
            assert clipboard()==bib
            def load_file(i):
                prev=len(receipt())
                click(right(files)[i])
                path="ATTACH0"+str(i+1)+"/file"
                wait_for(lambda:any(path in x for x in receipt()[prev:]),path,10)
                time.sleep(.45)
            def reader(name,n,copy=True):
                def valid(r):
                    v=nav(r)
                    return len(v)>=(2 if copy else 1) and len(v[0])==n and (not copy or len(v[1])==1) and not right(r)
                return nav(screen(name,valid,True))
            def step(button):
                prev=len(receipt())
                click(button)
                wait_for(lambda:any("/file" in x for x in receipt()[prev:]),"read following position")
                time.sleep(.28)
            load_file(0)
            rows=reader("first-pdf",2)
            assert clipboard()==bib,"opening a PDF overwrote the clipboard"
            sample_loaded(java)
            first="".join(f"Survey on public transit services in 2026. Page 1 row {i}\n" for i in range(1,56))
            check_copy(rows[1][0],first[:2048],"PDF first chunk")
            step(rows[0][1])
            rows=reader("next-chunk",3)
            check_copy(rows[1][0],first[2048:],"PDF second chunk")
            step(rows[0][2])
            rows=reader("blank-pdf",3,False)
            assert len(rows)==1 and clipboard()==first[2048:]
            record("blank PDF page has no copy button and leaves clipboard unchanged")
            step(rows[0][2])
            rows=reader("last-pdf",2)
            check_copy(rows[1][0],"Survey on public transit services in 2026. Page 3 row 1\n","PDF page three")
            step(rows[0][1])
            rows=reader("back-to-empty",3,False)
            step(rows[0][1])
            rows=reader("back-to-chunk",3)
            check_copy(rows[1][0],first[2048:],"return to exact preceding PDF chunk")
            step(rows[0][1])
            rows=reader("back-to-first",2)
            check_copy(rows[1][0],first[:2048],"return to PDF start")
            click(rows[0][0])
            documents=[("docx","Transit findings\nEvidence\t\n"),("xlsx","Sheet: Demand\nRow 3\tD3=122\n"),
                       ("unicode","x"*2047),("markdown","# Market"),("json",'{"year":2026}'),
                       ("csv","km,trips\n5,10"),("bibfile","@book{sample}")]
            for index,(name,value) in enumerate(documents,1):
                files=file_rows()
                load_file(index)
                rows=reader(name,2 if index==3 else 1)
                check_copy(rows[1][0],value,name)
                if index==3:
                    step(rows[0][1])
                    rows=reader("unicode-continuation",2)
                    check_copy(rows[1][0],"📚北京 | Bakı","Unicode continuation")
                click(rows[0][0])
            files=file_rows()
            click(nav(files)[0][0])
            screen("back-to-reference",detail)
            key("alt","b")
            wait_for(lambda:not Path(f"/proc/{java}").exists(),"stop owned Java session")
            record("return to reference and stop owned Java session")
            close()
            record("clean application exit")
        except Exception:
            print("VISITS",receipt()[-15:])
            if app.poll() is None:
                img=capture("failure",inline=True)
                print("BOXES",groups(img))
            raise

def packaged_backend():
    # A separate pass launches the actual packaged Main on an offline proxy.
    global APP,WIN
    config=HOME/"state/mnemosyne-preview/cc9340f/mnemosyne-desktop/settings.json"
    config.parent.mkdir(parents=True,mode=0o700,exist_ok=True)
    jar=BUNDLE/"target/mnemosyne.jar"
    config.write_text(json.dumps(dict(jar=str(jar),groups="42",user="",proxy="http://127.0.0.1:1",theme="aqua-graphite")))
    config.chmod(0o600)
    with process([BUNDLE/"test.sh","--launch","--display-backend",MODE],cwd=HOME) as app:
        APP=app
        WIN=wait_for(visible,"unmodified backend window",28)
        if X11:run("xdotool","windowfocus",WIN)
        time.sleep(1)
        key("alt","b")
        def child():
            for task in Path(f"/proc/{app.pid}/task").glob("*/children"):
                try:
                    for pid in task.read_text().split():
                        cmd=Path("/proc",pid,"cmdline").read_bytes().split(b"\0")
                        if os.fsencode(jar) in cmd and b"stdio" in cmd and b"-jar" in cmd:
                            return int(pid)
                except FileNotFoundError:pass
        pid=wait_for(child,"packaged Java child")
        time.sleep(4)
        assert child()==pid
        capture("original-backend",inline=True)
        key("alt","b")
        wait_for(lambda:not Path(f"/proc/{pid}").exists(),"stop original backend")
        close()
        record("started and stopped original mnemosyne.jar in a private offline profile")

def test_measure():
    global APP,WIN
    # Exercise the exact default launcher and JSON report shared with the user.
    with process([BUNDLE/"test.sh"],cwd=HOME) as runner:
        def report():
            assert runner.poll() is None
            return next(BUNDLE.glob("performance-*.json"),None)
        path=wait_for(report,"launcher's JSON measurements",47)
        result=json.loads(path.read_text())
        print("IDLE",json.dumps(result))
        assert result["source"]=="cc9340f0a0aac96c877eeb6191a06264804de721"
        assert result["binary_sha256"]=="d6989ed2db33f887eb90186635b9e01b85873cc7535e4138ec22c3798d8e9dd9"
        assert result["idle"]["seconds"]>=20 and result["idle_pass"]
        assert result["display"]==("x11" if X11 else "sway") and result["map_ms"]>0
        (OUT/"idle.json").write_text(json.dumps(result,indent=2))
        children=Path(f"/proc/{runner.pid}/task/{runner.pid}/children").read_text().split()
        pid=next(int(n) for n in children if Path(f"/proc/{n}/exe").resolve().name=="mnemosyne-desktop")
        class Desktop:
            def poll(self):
                return runner.poll()
            def wait(self,timeout):
                return runner.wait(timeout=timeout)
        APP=Desktop()
        APP.pid=pid
        WIN=wait_for(visible,"remaining test window")
        close()
        record("default test.sh measured the correct binary and left a usable window")

with display():
    if not X11:
        MOUSE=TestMouse()
        seats=json.loads(run("swaymsg","-r","-t","get_seats"))
        print("SEATS",[(s["name"],s["capabilities"]) for s in seats])
        with process(["wl-copy","--foreground","clipboard-ready"],stdout=subprocess.DEVNULL):
            time.sleep(.3)
            assert clipboard()=="clipboard-ready"
        record("isolated Wayland clipboard self-test")
    try:
        test_measure()
        packaged_backend()
        test_reader()
    finally:
        (OUT/"checks.json").write_text(json.dumps(checks,indent=2))
print("RESULT",MODE,len(checks),"checks passed")
