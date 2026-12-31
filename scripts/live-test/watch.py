"""独立的看门狗，和测试脚本不在一个进程里。测试脚本被强杀、卡死、超时，或使用者动了键鼠、锁了屏，
都由它结束登记过的进程（测试版 ProTool、测试窗口），松开鼠标，并确认屏幕上没有留下它们的窗口。
只结束登记表里、并且程序路径和启动时间都对得上的进程。
用法：watch.py 登记表 测试脚本的进程号 最多几秒"""
import sys,os,json,time,subprocess,signal
reg,runner,limit=sys.argv[1],int(sys.argv[2]),float(sys.argv[3]); S=os.path.dirname(reg); begin=time.time()
FAKE=os.environ.get('WATCH_FAKE_IDLE') # 只供验证看门狗本身
def log(*a): print(time.strftime('%T'),*a,file=open(reg+'.log','a'),flush=True)
def table(): 
    try: return json.load(open(reg))
    except Exception: return []
def ident(pid): return subprocess.run(['ps','-o','lstart=,comm=','-p',str(pid)],capture_output=True,text=True).stdout.strip()
class Ev:
    def __init__(s): s.p=subprocess.Popen([S+'/ev'],stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True)
    def __call__(s,*a): s.p.stdin.write('\t'.join(map(str,a))+'\n'); s.p.stdin.flush(); return json.loads(s.p.stdout.readline())['r']
def locked(): return b'"CGSSessionScreenIsLocked"=Yes' in subprocess.run(['ioreg','-n','Root','-d1'],capture_output=True).stdout
def alive(pid): # 已经死掉、只是还没被收走的不算活着
    st=subprocess.run(['ps','-o','stat=','-p',str(pid)],capture_output=True,text=True).stdout.strip(); return bool(st) and st[0]!='Z'
def main():
    if os.fork(): return
    os.setsid()
    for s in(signal.SIGHUP,signal.SIGINT): signal.signal(s,signal.SIG_IGN)
    ev=Ev(); open(reg+'.ready','w').write(str(os.getpid())); log('开始，盯着',runner); why=''; n=0
    while not why:
        idle=float(open(FAKE).read()) if FAKE and os.path.exists(FAKE) else ev('idle'); n+=1
        # 模拟的键鼠不影响系统统计的空闲时间，所以只要空闲时间比开始到现在还短，就是使用者动了
        if idle<time.time()-begin-0.3: why='使用者动了键鼠'
        elif n%3==0 and not alive(runner): why='测试脚本没了'
        elif os.path.exists(reg+'.done'): why='正常结束'
        elif time.time()-begin>limit: why='超时'
        elif n%5==0 and not FAKE and locked(): why='锁屏了'
        else: time.sleep(.1)
    if why!='正常结束': open(reg+'.stop','w').write(why)
    t=table(); mine=[p for p in t if ident(p['pid'])==p['id']]
    for p in mine:
        try: os.kill(p['pid'],signal.SIGKILL)
        except OSError: pass
    time.sleep(.4); ev('up')
    if why in('超时',) and alive(runner): os.kill(runner,signal.SIGTERM)
    left=[p['pid'] for p in t if ident(p['pid'])==p['id'] and alive(p['pid'])]; wins=[w for p in t for w in ev('wins',p['pid'])]
    log(why,'结束了',[p['pid'] for p in mine],'还在的进程',left,'还在的窗口',len(wins)); ev.p.stdin.close(); open(reg+'.over','w').write(json.dumps(dict(why=why,killed=len(mine),left=left,wins=len(wins)),ensure_ascii=False))
main()
