"""真实键鼠测试的底座。会占用键盘和鼠标，必须先征得使用者同意。
安全规则：键鼠空闲满 10 分钟、没锁屏才开始；一批最多 2 分钟；使用者一动就立刻收掉；
另有 watch.py 在独立的进程里看着，测试脚本就算被强杀也会清理。标为 noclip 的组不碰剪贴板。"""
import sys,json,subprocess,time,os,shutil,glob,re,atexit,signal,threading
HERE=os.path.dirname(os.path.abspath(__file__)); S=os.environ.get('OUT') or '/tmp/protool-live-test'; os.makedirs(S+'/live',exist_ok=True)
GROUP_LIMIT=115; IDLE=int(os.environ.get('IDLE','600')); IDLE_LIMIT=int(os.environ.get('WAIT','600')) # 秒：一批最多跑多久、要先空闲多久、最多等多久
def build():
    # 部分版本的命令行工具里 SwiftBridging 重复定义，编译会失败；遇到就用空文件盖住多余的那份
    d='/Library/Developer/CommandLineTools/usr/include/swift'; extra=[]
    if os.path.exists(d+'/module.modulemap') and os.path.exists(d+'/bridging.modulemap'):
        open(S+'/live/empty.modulemap','w').close(); y=S+'/live/overlay.json'; extra=['-vfsoverlay',y]
        json.dump({'version':0,'case-sensitive':'false','roots':[{'type':'directory','name':d,'contents':[{'type':'file','name':'module.modulemap','external-contents':S+'/live/empty.modulemap'}]}]},open(y,'w'))
    for n in('ev','target','mov'):
        if not os.path.exists(f'{S}/live/{n}') or os.path.getmtime(f'{S}/live/{n}')<os.path.getmtime(f'{HERE}/{n}.swift'): subprocess.run(['swiftc','-O',*extra,f'{HERE}/{n}.swift','-o',f'{S}/live/{n}'],check=True)
class Late(Exception): pass
FIRST=[0] # 这次离开期间第一批开始的时间
def wait_idle(ev,sec):
    end=min(time.time()+IDLE_LIMIT,float(os.environ.get('UNTIL','inf'))) # UNTIL：到这个时刻（秒）就不再开始
    agreed='IDLE' in os.environ # 使用者当次同意马上测，不用避开自动锁屏
    def rest(): # 每批都会推迟自动锁屏，所以使用者离开一次，最多连着跑 15 分钟，剩下的等下次
        i=ev('idle')
        if FIRST[0] and i<time.time()-FIRST[0]: FIRST[0]=0 # 使用者回来过
        return i<sec or not agreed and FIRST[0] and time.time()-FIRST[0]>900
    while locked() or rest():
        if time.time()>end: raise Late('没有等到空闲')
        time.sleep(1 if agreed else 5)
    FIRST[0]=FIRST[0] or time.time()
LIVE=[] # 正在跑的应用，退出时逐个收掉
@atexit.register
def sweep():
    for a in list(LIVE): a.stop()
for _s in(signal.SIGTERM,signal.SIGINT,signal.SIGHUP): signal.signal(_s,lambda n,f:(_ for _ in()).throw(SystemExit(1)))
REP=os.path.expanduser('~/Library/Logs/DiagnosticReports')
class Busy(Exception): pass
class Fail(Exception): pass
KEY=dict(enter=36,esc=53,tab=48,space=49,back=51,left=123,right=124,down=125,up=126,a=0,s=1,d=2,f=3,k=40,z=6,c=8,v=9,r=15,t=17,o=31,p=35,m=46,comma=43,q=12,w=13,n=45,J=38,K=40,L=37,U=32,I=34,Y=16,F5=96,F6=97,F7=98,F8=100,F9=101,F10=109,**{'1':18,'2':19,'3':20,'4':21,'5':23,'6':22,'7':26,'8':28,'9':25,'0':29})
HOT={'panel':'Ctrl+Alt+Shift+KeyJ','clips':'Ctrl+Alt+Shift+KeyK','shot':'Ctrl+Alt+Shift+KeyL','record':'Ctrl+Alt+Shift+KeyU','text':'Ctrl+Alt+Shift+KeyI','files':'Ctrl+Alt+Shift+KeyY'}
HK=dict(panel='J',clips='K',shot='L',record='U',text='I',files='Y')
IGN={'Window Server','飞连助手','程序坞','ChatGPT','Dock'}
def locked(): return b'"CGSSessionScreenIsLocked"=Yes' in subprocess.run(['ioreg','-n','Root','-d1'],capture_output=True).stdout
class Ev:
    def __init__(s): s.p=subprocess.Popen([S+'/live/ev'],stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True); s.t0=None
    last=0
    def __call__(s,*a):
        try: return s.send(*a)
        finally:
            if a[0] in('key','flags','type','move','click','rclick','drag','haul','wheel'): s.last=time.time()
    def send(s,*a):
        if a[0] in('key','flags','type','click','rclick','drag','haul','wheel') and locked(): raise Busy('锁屏了')
        s.p.stdin.write('\t'.join(str(x) for x in a)+'\n'); s.p.stdin.flush(); return json.loads(s.p.stdout.readline())['r']
class App:
    def __init__(s,path,name='t',settings=None,fresh=True,args=(),wait=IDLE,noclip=False):
        s.noclip=noclip
        s.name=name; s.ev=Ev(); s.dir=f'{S}/live/data-{name}'; s.path=path; s.args=args; s.log=open(f'{S}/live/{name}.out','w' if fresh else 'a'); s.p=None; s.t0=0
        if fresh: shutil.rmtree(s.dir,ignore_errors=True)
        os.makedirs(s.dir,exist_ok=True); s.set=dict(hotkeys=HOT,guide_seen=True,**(settings or {}))
        if fresh: json.dump(s.set,open(s.dir+'/settings.json','w'))
        wait_idle(s.ev,wait)
        s.begin=time.time(); s.home=s.ev('cursor'); s.saved=0 if noclip else s.ev('save'); s.reports=set(glob.glob(REP+'/pro-tool*')); s.kids=[]; s.why=''; s.over=False; s.table=[]; LIVE.append(s)
        s.reg_file=f'{S}/live/watch-{name}'; [os.path.exists(s.reg_file+x) and os.remove(s.reg_file+x) for x in('','.over','.stop','.done','.ready')]
        subprocess.run([sys.executable,HERE+'/watch.py',s.reg_file,str(os.getpid()),str(GROUP_LIMIT+8)],check=True)
        end=time.time()+5
        while not os.path.exists(s.reg_file+'.ready'):
            if time.time()>end: raise Fail('看门狗没有启动')
            time.sleep(.05)
        s.watch=int(open(s.reg_file+'.ready').read())
        s.reg(subprocess.Popen(['caffeinate','-u','-t',str(GROUP_LIMIT)])); s.start(); threading.Thread(target=s.guard,daemon=True).start()
    def reg(s,p):
        # 登记给看门狗：只有号码、启动时间和路径都对得上才会被结束
        time.sleep(.05); i=subprocess.run(['ps','-o','lstart=,comm=','-p',str(p.pid)],capture_output=True,text=True).stdout.strip(); s.table.append(dict(pid=p.pid,id=i))
        json.dump(s.table,open(s.reg_file+'.tmp','w')); os.replace(s.reg_file+'.tmp',s.reg_file); s.kids.append(p) if p is not s.p else None; return p
    def guard(s):
        # 另开一个驱动来看，不和主线程抢。只要使用者动了键鼠、锁屏或超时，立刻结束应用，界面随之全部消失
        ev=Ev()
        while not s.over:
            t=time.time()
            if t-s.begin>GROUP_LIMIT: s.why='超过总时限'
            elif locked(): s.why='锁屏了'
            elif os.path.exists(s.reg_file+'.stop'): s.why='看门狗：'+open(s.reg_file+'.stop').read()
            elif ev('idle')<t-max(s.begin,s.ev.last)-0.4: s.why='用户动了键鼠'
            if s.why:
                for p in[s.p,*s.kids]:
                    if p and p.poll() is None: p.kill()
                break
            time.sleep(.15)
        ev.p.stdin.close()
    def start(s):
        s.p=subprocess.Popen([s.path+'/Contents/MacOS/pro-tool',*s.args],env={**os.environ,'PROTOOL_DATA_DIR':s.dir,**({'PROTOOL_NO_CLIPBOARD':'1'} if s.noclip else {})},stdout=s.log,stderr=s.log); s.pid=s.p.pid; s.reg(s.p); time.sleep(3)
    def ok(s):
        if s.why: raise Busy(s.why)
        if locked(): raise Busy('锁屏了')
        if s.ev('idle')<time.time()-max(s.begin,s.ev.last)-0.4: raise Busy('用户动了键鼠')
    def alive(s): return s.p.poll() is None
    def wins(s): return [w for w in s.ev('wins',s.pid) if w['h']>30 and w['layer']!=25]
    def crashes(s): time.sleep(1.5); return [os.path.basename(f) for f in set(glob.glob(REP+'/pro-tool*'))-s.reports]
    def hot(s,n): s.ok(); s.ev('key',KEY[HK[n]],'tos'); time.sleep(.6)
    def focused(s):
        f=s.ev('focus',s.pid); return f.get('pid')==s.pid or f.get('keyMain'), f
    def mine(s):
        ok,f=s.focused()
        if not ok:
            # 网页进程持有焦点元素时，pid 是 WebContent；以“前台应用不变 + 本应用有键盘窗口”为准
            if 'key' in f and s.wins(): return
            raise Fail(f'键盘不在 ProTool：{f}')
    def key(s,k,m='',n=1,gap=.12):
        for _ in range(n): s.ok(); s.mine(); s.ev('key',KEY[k],m); time.sleep(gap)
    def type(s,t): s.ok(); s.mine(); s.ev('type',t); time.sleep(.5)
    def under(s,x,y):
        t=[w for w in s.ev('wins') if w['app'] not in IGN and w['x']<=x<w['x']+w['w'] and w['y']<=y<w['y']+w['h']]
        return t[0] if t else {}
    def at(s,x,y):
        s.ok(); t=s.under(x,y)
        if t.get('pid')!=s.pid: raise Fail(f'({x:.0f},{y:.0f}) 上面不是 ProTool：{t}')
    def click(s,x,y,n=1): s.at(x,y); s.ev('click',x,y,n); time.sleep(.4)
    def rclick(s,x,y): s.at(x,y); s.ev('rclick',x,y); time.sleep(.4)
    def drag(s,a,b,c,d): s.at(a,b); s.ev('drag',a,b,c,d); time.sleep(.3)
    def ax(s,win=None):
        for _ in range(4):
            n=s.ev('ax',s.pid)
            if any(x['role']=='AXWebArea' for x in n) and len(n)>3: break
            time.sleep(.4)
        return n
    def text(s): return ' | '.join(str(n.get('v') or n.get('t') or n.get('d')) for n in s.ax() if n.get('v') or n.get('t') or n.get('d'))
    def find(s,t,role=None):
        c=[n for n in s.ax() if t in ' '.join(str(n.get(k,'')) for k in 'tvd') and (not role or n['role']==role) and n.get('w',0)>0]
        if not c: raise Fail(f'界面上没有“{t}”')
        return min(c,key=lambda n:n['w']*n['h'])
    def tap(s,t,role=None,n=1): e=s.find(t,role); s.click(e['x']+e['w']/2,e['y']+e['h']/2,n)
    def wait(s,f,sec=6,what=''):
        end=time.time()+sec
        while time.time()<end:
            v=f()
            if v: return v
            time.sleep(.15)
        raise Fail('等不到：'+what)
    def shot(s,name,w=None):
        w=w or (s.wins() or [None])[0]
        if w: os.makedirs(S+'/live/shots',exist_ok=True); subprocess.run(['screencapture','-x','-l%d'%w['id'],f'{S}/live/shots/{name}.png'])
    def stop(s,restore=True):
        if s.over: return
        s.over=True
        if s in LIVE: LIVE.remove(s)
        for p in[s.p,*s.kids]:
            if p and p.poll() is None:
                p.terminate()
                try: p.wait(5)
                except subprocess.TimeoutExpired: p.kill()
        try: s.ev.send('up'); s.ev.send('restore') if restore and not s.noclip else None; s.ev.send('move',*s.home) if not s.why else None; s.ev.p.stdin.close()
        except Exception as e: print('  收尾：',e,flush=True)
        s.log.close(); open(s.reg_file+'.done','w').close(); end=time.time()+6
        while not os.path.exists(s.reg_file+'.over') and time.time()<end: time.sleep(.05)
        s.left=open(s.reg_file+'.over').read() if os.path.exists(s.reg_file+'.over') else '看门狗没有回报'; print('   收尾',s.left,flush=True)
    def wrote(s): return [x[2:].replace('[写剪贴板] ','',1) for x in open(f'{S}/live/{s.name}.out').read().splitlines() if x.startswith('  [写剪贴板]')]
