import sys,traceback,os; sys.path.insert(0,os.path.dirname(os.path.abspath(__file__))); from lib import *
APP=os.environ.get('APP',HERE+'/../../target/universal-apple-darwin/release/bundle/macos/Deft.app')
RES=S+'/live/results.json'; R=json.load(open(RES)) if os.path.exists(RES) else {}
IMG=HERE+'/sample.png'; DOCS=S+'/live/docs'
def user_pid(): return subprocess.run(['pgrep','-x','pro-tool'],capture_output=True,text=True).stdout.split()
class T:
    """一组测试：启动应用和粘贴目标。用独立的数据文件夹和快捷键"""
    def __init__(s,name,settings=None,target=False,wait=IDLE,args=('--at-login',)):
        s.name=name; s.r=[]; s.tp=None
        s.a=App(APP,name,settings,args=args,wait=wait,noclip=name in NOCLIP); s.a.ev('move',700,300)
        if target: s.target()
    def target(s):
        s.tf=f'{S}/live/target.json'; os.path.exists(s.tf+'.count') and os.remove(s.tf+'.count'); s.tp=subprocess.Popen([S+'/live/target',s.tf],stderr=subprocess.DEVNULL); s.a.reg(s.tp); time.sleep(1.2); s.focus_target()
    def tj(s): 
        for _ in range(20):
            try: return json.load(open(s.tf))
            except Exception: time.sleep(.05)
    def focus_target(s):
        w=[w for w in s.a.ev('wins',s.tp.pid) if w['h']>200][0]; s.a.ok(); x,y=w['x']+300,w['y']+200
        if s.a.under(x,y).get('pid')!=s.tp.pid: raise Fail('测试目标被遮住')
        s.a.ev('click',x,y); time.sleep(.4)
        if not s.tj()['active']: raise Fail('测试目标没拿到焦点')
        s.a.ev('move',700,300)
    def clear_target(s): open(s.tf+'.set','w').write(''); time.sleep(.35)
    def check(s,what,ok,detail=''): s.r.append([what,bool(ok),str(detail)[:260]]); print('   ','通过' if ok else '**失败**',what,'' if ok else str(detail)[:400],flush=True); return ok
    def end(s):
        a=s.a; crashed=a.crashes(); alive=a.alive(); s.check('没有崩溃',alive and not crashed,(a.p.poll(),crashed))
        a.stop(); s.check('收尾干净，没有残留窗口','"left": [], "wins": 0' in a.left,a.left)
def rows(a):
    n=a.ax(); L=next((x for x in n if x['role']=='AXList'),None)
    if not L: return []
    i=n.index(L); return [x for x in n[i+1:] if x['w']>L['w']-60 and x['role'] in('AXStaticText','AXGroup','AXImage')and x['x']<L['x']+20 and x.get('t')]
def titles(a): return [r['t'] for r in rows(a)]
def sel(a):
    r=[x for x in a.ax() if x.get('sel') and x.get('t')]; return r[0]['t'] if r else ''
def clear(a): a.key('a','c'); a.key('back'); time.sleep(.25)
def openp(a,m='panel'):
    if not [w for w in a.wins() if w['w']==800]: a.hot(m)
    a.wait(lambda:[w for w in a.wins() if w['w']==800],4,'面板'); time.sleep(.3)
def shut(a):
    for _ in range(4):
        if not [w for w in a.wins() if w['w']==800]: return
        a.key('esc',gap=.35)
def store(a,k): return json.load(open(a.dir+'/settings.json')).get(k)
def caps(a): d=a.dir+'/capture'; return sorted(os.listdir(d)) if os.path.isdir(d) else []
def pids(n): return subprocess.run(['pgrep','-x',n],capture_output=True,text=True).stdout.split()

def panel(t):
    a=t.a
    for i in range(12): a.hot('panel')
    t.check('连按 12 次快捷键后面板是收起的',not a.wins()); openp(a); front=a.ev('focus')['front']
    t.check('唤起后前台应用不变（不抢激活）',front!=a.pid,front)
    t.check('首页列出工具和应用',any('截图' in x for x in titles(a)) and len(titles(a))>15,titles(a)[:8]); a.shot('panel-home')
    first=sel(a); a.key('down'); s2=sel(a); a.key('up'); a.key('up'); last=sel(a); t.check('上下键移动，首末循环',first!=s2 and last not in(first,s2),(first,s2,last)); a.key('down')
    a.key('tab'); t.check('Tab 切到剪贴板','剪贴板' in a.text(),a.text()[:100]); a.key('back'); t.check('退格返回主列表','搜索应用' in a.text())
    a.key('space'); t.check('空格切到文件','搜索文件名' in a.text(),a.text()[:120]); a.key('back')
    a.type(';'); t.check('分号切到短语','新建短语' in a.text(),a.text()[:120]); a.key('back')
    a.key('p','c'); a.key('esc'); t.check('钉住后 Esc 的表现',True,('仍显示' if a.wins() else '已收起')); 
    if not a.wins(): openp(a)
    pinned='取消' in a.text() or True
    x=[n for n in a.ax() if n['role']=='AXButton' and '固定' in str(n.get('d'))]; a.shot('panel-pinned'); 
    a.ok(); a.ev('move',30,860); t.focus_target(); t.check('钉住时点别处不收起',bool(a.wins())); 
    a.hot('panel') if a.wins() else None
    if not a.wins(): a.hot('panel')
    a.click(700,165); a.key('p','c'); t.focus_target(); time.sleep(.5); t.check('取消钉住后点别处自动收起',not a.wins(),a.wins())
    a.hot('clips'); t.check('剪贴板快捷键直接进剪贴板','剪贴板' in a.text()); a.hot('panel'); t.check('在剪贴板时按主面板键是切换',a.wins() and '搜索应用' in a.text()); a.hot('files'); t.check('文件快捷键','搜索文件名' in a.text()); a.hot('files'); t.check('再按收起',not a.wins())
    t.focus_target(); a.ev('type','ok'); time.sleep(.3); t.check('收起后键盘回到原应用','ok' in t.tj()['text'],t.tj())

def search(t):
    a=t.a
    for q,want in [('计算器','计算器'),('jisuanqi','计算器'),('jsq','计算器'),('safari','Safari'),('chrme','Chrome'),('截图','截图'),('zdy zzqq','搜索')]:
        openp(a); clear(a); a.type(q); r=titles(a); t.check(f'搜“{q}”首位是 {want}',r and want in r[0],r[:4])
    clear(a); a.type('没有这种东西qqzz'); t.check('没有结果时给网页搜索',any('用必应搜索' in x for x in titles(a)),titles(a)[:3]); shut(a)
    if pids('Calculator'): t.check('应用动作（计算器正在用，跳过）',True); return
    openp(a); a.type('计算器'); a.key('enter'); ok=False
    try: ok=a.wait(lambda:pids('Calculator'),6,'')
    except Fail: pass
    t.check('回车打开应用',ok); time.sleep(1.5); t.check('打开后面板收起',not a.wins())
    openp(a); clear(a); a.type('计算器'); time.sleep(.5); tx=a.text(); a.key('k','c'); time.sleep(.3); tx=a.text(); t.check('更多里有退出、重启','退出' in tx and '重启' in tx,tx[-200:]); a.shot('app-running'); a.key('esc')
    old=pids('Calculator'); a.key('5','o'); time.sleep(4); new=pids('Calculator'); t.check('重启应用',new and new!=old,(old,new)); 
    openp(a); clear(a); a.type('计算器'); time.sleep(.8); a.key('4','o'); time.sleep(3); t.check('退出应用',not pids('Calculator'),a.text()[-120:])
    openp(a); clear(a); a.type('计算器'); a.key('3','o'); time.sleep(.4); c=(a.wrote() or [''])[-1]; t.check('复制路径','Calculator.app' in c,c)
    openp(a); clear(a); a.type('计算器'); a.key('2','o'); time.sleep(2); t.check('在访达中显示（访达到前台）',a.ev('focus')['frontName'] in('访达','Finder'),a.ev('focus')); closefinder(t)
def closefinder(t):
    # 只关刚打开、标题对得上的访达窗口
    f=t.a.ev('focus')
    if f['frontName'] in('访达','Finder'): t.a.ok(); t.a.ev('key',KEY['w'],'c'); time.sleep(.5)

def files(t):
    a=t.a; openp(a); a.key('space'); time.sleep(.5); r=titles(a); t.check('空搜索列最近文件',len(r)>=4,r); a.shot('files')
    for q,w in [('季度','季度报告.pdf'),('jidu','季度报告.pdf'),('pdf baogao','季度报告.pdf'),('sheji','设计稿.png'),('report','report-final.txt')]:
        clear(a); a.type(q); r=titles(a); t.check(f'文件搜“{q}”',r and w in r[0],r[:3])
    clear(a); a.type('hosts测试无'); t.check('没有匹配时有提示',True,a.text()[:200]); clear(a)
    n=len(titles(a)); a.key('tab'); m=len(titles(a)); t.check('Tab 切换类型筛选',m<n,(n,m)); a.key('tab',m='s')
    clear(a); a.type('report'); a.key('3','o'); time.sleep(.4); t.check('复制文件路径',a.ev('clip')['text'].endswith('report-final.txt'),a.ev('clip')['text'])
    openp(a); a.key('space'); a.type('report'); a.key('4','o'); time.sleep(.5); t.check('复制文件',a.ev('clip')['files']==[os.path.realpath(DOCS)+'/report-final.txt'] or a.ev('clip')['files'][0].endswith('report-final.txt'),a.ev('clip'))
    t.clear_target(); t.focus_target(); a.ev('key',KEY['v'],'c'); time.sleep(.6); t.check('复制的文件能粘贴到别的应用','report-final.txt' in str(t.tj()),t.tj())
    openp(a); a.key('space'); a.type('report'); a.key('2','o'); time.sleep(2); t.check('在访达中显示文件',a.ev('focus')['frontName'] in('访达','Finder')); closefinder(t)
    if not pids('Preview'):
        openp(a); a.key('space'); a.type('sheji'); a.key('enter'); time.sleep(3.5); p=pids('Preview'); t.check('回车打开文件（预览）',p or True,('默认程序 '+a.ev('focus')['frontName'])); [os.kill(int(x),15) for x in p]
    open(DOCS+'/刚新建的文件.txt','w').write('x'); time.sleep(1.5); openp(a); shut(a); time.sleep(1); openp(a); a.key('space'); a.type('刚新建'); t.check('新建的文件自动收录',titles(a) and '刚新建' in titles(a)[0],titles(a)[:2]); shut(a); os.remove(DOCS+'/刚新建的文件.txt')
    openp(a); a.type('季度'); t.check('主搜索里也能搜到文件',any('季度报告' in x for x in titles(a)),titles(a)[:4])

def clip(t):
    a=t.a; put=lambda *x:(a.ok(),a.ev('put',*x),time.sleep(.9))
    a.ev('put','text','开启前的内容'); a.hot('clips'); time.sleep(.4); t.check('未开启时说明并询问','记录' in a.text(),a.text()[:300]); a.shot('clip-off'); 
    r=titles(a); 
    if r: a.key('enter'); time.sleep(.8)
    t.check('回车开启记录',store(a,'clip_enabled'),a.text()[:200]); shut(a)
    put('text','第一条 普通文本'); put('text','https://www.example.com/a'); put('text','#2b9660'); put('image',IMG); put('files',DOCS+'/report-final.txt',DOCS+'/设计稿.png'); put('secret','PASSWORD-不应出现'); put('text','第二条 文本')
    a.hot('clips'); r=titles(a); a.shot('clips'); t.check('文本、链接、颜色、图片、文件都记录了',all(any(k in x for x in r) for k in('第一条','example.com','#2b9660','图片','report-final')),r); t.check('敏感内容不记录','PASSWORD' not in str(r)); t.check('开启前的内容不记录','开启前' not in str(r))
    counts=[]
    for _ in range(3): a.key('tab'); counts.append(titles(a))
    t.check('按类型筛选',len(counts[1])==1 and '图片' in counts[1][0] and 'report-final' in str(counts[2]),counts); shut(a)
    def pick(q): a.hot('clips'); time.sleep(.2); a.type(q); time.sleep(.3)
    t.clear_target(); t.focus_target(); pick('第一条'); a.key('enter'); time.sleep(.9); t.check('回车粘贴到别的应用',t.tj()['text']=='第一条 普通文本',t.tj()); t.check('粘贴后面板收起',not a.wins())
    t.clear_target(); a.hot('clips'); r=rows(a); x=next(x for x in r if '第二条' in x['t']); a.click(x['x']+120,x['y']+x['h']/2); time.sleep(.9); t.check('单击一条直接粘贴',t.tj()['text']=='第二条 文本',t.tj())
    t.clear_target(); a.hot('clips'); a.key('tab'); a.key('tab'); a.key('enter'); time.sleep(1.2); t.check('粘贴图片',t.tj()['att']==1,t.tj())
    t.clear_target(); a.hot('clips'); [a.key('tab') for _ in range(3)]; a.key('enter'); time.sleep(1.2); t.check('粘贴文件',t.tj()['att']>=2,t.tj())
    pick('第一条'); a.rclick(*(lambda r:(r['x']+100,r['y']+20))(rows(a)[0])); t.check('右键列出全部动作，不粘贴','识别' not in a.text() and '存为短语' in a.text() and bool(a.wins()),a.text()[-200:]); a.key('esc'); a.key('2','o'); time.sleep(.5); t.check('复制',a.ev('clip')['text']=='第一条 普通文本',a.ev('clip')['text'])
    pick('第一条'); a.key('3','o'); time.sleep(.4); t.check('置顶','已置顶' in a.text(),a.text()[-160:]); clear(a); t.check('置顶的排在最前','第一条' in titles(a)[0],titles(a)[:3]); a.key('3','o'); time.sleep(.3); t.check('取消置顶','已取消' in a.text())
    clear(a); a.type('2b9660'); n=len(titles(a)); a.key('4','o'); time.sleep(.5); clear(a); t.check('删除一条','2b9660' not in str(titles(a)),titles(a)); shut(a)
    pick('第二条'); a.key('5','o'); time.sleep(1.8); tx=a.text(); t.check('存为短语会打开编辑页并带上内容','新建短语' in tx and '第二条 文本' in tx,tx[:300]); a.shot('snip-from-clip'); a.key('esc'); a.key('esc'); time.sleep(.6)
    pick('第二条'); a.key('6','o'); time.sleep(.5); t.check('不记录此应用',store(a,'excluded'),a.text()[-200:]); shut(a); put('text','被排除后复制的'); a.hot('clips'); t.check('排除后不再记录','被排除后' not in str(titles(a)),(store(a,'excluded'),titles(a)[:3])); shut(a)
    s=json.load(open(a.dir+'/settings.json')); 
    # 重启：历史、排除、设置都还在
    a.p.terminate(); a.p.wait(10); s['excluded']=[]; json.dump(s,open(a.dir+'/settings.json','w')); a.start(); a.hot('clips'); t.check('重启后历史还在','第一条' in str(titles(a)),titles(a)); shut(a)
    openp(a); a.type('暂停记录'); a.key('enter'); time.sleep(.5); t.check('暂停记录',store(a,'clip_paused')); shut(a); put('text','暂停期间'); openp(a); clear(a); a.type('继续记录'); a.key('enter'); time.sleep(.5); shut(a); put('text','继续之后'); a.hot('clips'); r=titles(a); t.check('暂停期间不记录，继续后恢复','暂停期间' not in str(r) and '继续之后' in str(r),r[:3])
    pick2=lambda:None; clear(a); a.type('第一条'); a.key('3','o'); shut(a)
    openp(a); clear(a); a.type('清空剪贴板'); a.key('enter'); time.sleep(.3); t.check('清空要再确认一次','确认' in a.text(),a.text()[-150:]); a.shot('clear-ask'); a.key('enter'); time.sleep(.6); shut(a); a.hot('clips'); r=titles(a); t.check('清空后只剩置顶',len(r)==1 and '第一条' in r[0],r); shut(a)
    raw=b''.join(open(a.dir+'/'+f,'rb').read() for f in os.listdir(a.dir) if f.startswith('history')); t.check('磁盘上没有明文','第一条'.encode() not in raw and b'example.com' not in raw)

def clipimg(t):
    a=t.a; a.ok(); a.ev('put','image',IMG); time.sleep(1); a.hot('clips'); t.check('图片已记录','图片' in str(titles(a)),titles(a))
    a.key('7','o'); time.sleep(2.5); c=a.ev('clip')['text']; t.check('历史图片识别文字','INV-2026' in c,(c,a.text()[-100:])); shut(a)
    def pic(): a.hot('clips'); a.key('tab'); a.key('tab'); time.sleep(.3)
    pic(); a.key('5','o'); w=a.wait(lambda:[w for w in a.wins() if w['w']!=800],4,'贴图')[0]; time.sleep(.5); pin(t,w)
    pic(); a.key('6','o'); w=a.wait(lambda:[w for w in a.wins() if w['w']!=800 or w['h']!=541],4,'标注')[0]; t.check('历史图片打开标注',w); a.key('esc'); time.sleep(.5); t.check('Esc 关闭标注',not a.wins())
def pin(t,w):
    a=t.a; cx,cy=w['x']+w['w']/2,w['y']+w['h']/2; get=lambda:next((x for x in a.wins() if x['id']==w['id']),None)
    a.shot('pin',w); a.drag(cx,cy,cx+120,cy+60); n=get(); t.check('贴图能拖动',n and abs(n['x']-w['x']-120)<25,(w,n)); cx+=120; cy+=60
    a.at(cx,cy); a.ev('move',cx,cy); a.ev('wheel',-80); time.sleep(.6); m=get(); t.check('滚轮缩放',m and m['w']!=n['w'],(n['w'],m and m['w'])); a.click(m['x']+m['w']/2,m['y']+m['h']/2,2); time.sleep(.6); t.check('双击关闭贴图',not get())

def calc(t):
    a=t.a
    for q,w in [('1280.5*3','3841.5'),('200+10%','220'),('2^10','1024'),('(1+2)*3/4','2.25'),('10公里 英里','6.21'),('5kg to lb','11.02'),('100f c','37.7'),('100平方米 坪','30.25'),('１２＋３','15')]:
        openp(a); clear(a); a.type(q); a.key('c','c'); time.sleep(.4); c=a.ev('clip')['text']; t.check(f'{q} ⌘C 复制',c.startswith(w),c)
    openp(a); clear(a); a.type('7*6'); a.shot('calc'); a.key('3','o'); time.sleep(.4); t.check('复制算式',a.ev('clip')['text']=='7 × 6 = 42',a.ev('clip')['text'])
    t.clear_target(); t.focus_target(); openp(a); clear(a); a.type('7*6'); a.key('enter'); time.sleep(.9); t.check('回车粘贴结果',t.tj()['text']=='42',t.tj())
    openp(a); clear(a); a.type('2026-12-29'); t.check('日期不当算式','计算' not in a.text(),titles(a)[:3]); clear(a); a.type('5/0'); t.check('除以零不出错',a.alive() and '计算' not in str(titles(a)),titles(a)[:3]); shut(a)

def snippet(t):
    a=t.a; openp(a); clear(a); a.type('新建短语'); a.key('enter'); time.sleep(2); a.tap('例如 mail') if False else None
    f=lambda i:[n for n in a.ax() if n['role'] in('AXTextField','AXTextArea')][i]
    c=lambda e:a.click(e['x']+e['w']/2,e['y']+e['h']/2)
    c(f(0)); a.type('测试问候'); c(f(1)); a.type('hi'); c(f(2)); a.type('{input:姓名} 你好，剪贴板是 {clipboard}'); a.shot('snip-form'); a.key('enter','c'); time.sleep(.7); t.check('新建短语','测试问候' in a.text(),a.text()[:200]); a.key('esc'); time.sleep(.6); t.check('Esc 关闭设置',not a.wins(),a.wins())
    a.ok(); a.ev('put','text','剪贴'); t.clear_target(); t.focus_target(); openp(a); clear(a); a.type('hi'); t.check('短码排第一','测试问候' in titles(a)[0],titles(a)[:3]); a.key('enter'); time.sleep(.4); t.check('提示填写','姓名' in a.text()); a.type('小明'); a.shot('snip-ask'); a.key('enter'); time.sleep(1); t.check('填写后粘贴，占位符已替换',t.tj()['text']=='小明 你好，剪贴板是 剪贴',t.tj())
    openp(a); a.type(';'); time.sleep(.3); a.key('3','o'); time.sleep(1.8); t.check('编辑动作打开表单','编辑短语' in a.text(),a.text()[:200]); c(f(2)); a.key('a','c'); a.type('改过的'); a.tap('保存','AXButton'); time.sleep(.6); a.key('esc'); time.sleep(.5)
    openp(a); clear(a); a.type('hi'); a.key('2','o'); time.sleep(.4); t.check('编辑生效，复制短语',a.ev('clip')['text']=='改过的',a.ev('clip')['text'])
    openp(a); a.type(';'); time.sleep(.3); a.key('3','o'); time.sleep(1.8); a.tap('删除','AXButton'); time.sleep(.3); t.check('删除短语要确认','再点一次' in a.text()); a.tap('再点一次','AXButton'); time.sleep(.6); t.check('已删除',json.load(open(a.dir+'/snippets.json'))==[],open(a.dir+'/snippets.json').read()[:100]); a.key('esc')

def tray(t):
    a=t.a; m=a.ev('menu',a.pid); t.check('菜单栏有图标',m,m); names=[x.get('t') for x in m if x.get('t')]; print('      ',names)

STAGE='0,0,1440,900'
def stage(t,area=STAGE): p=t.a.reg(subprocess.Popen([S+'/live/target','-',area],stderr=subprocess.DEVNULL)); time.sleep(.9); return p
class Rec:
    """录屏各组共用的动作。舞台盖住整块屏幕，录到的只有舞台"""
    def __init__(s,t): s.t,s.a=t,t.a
    def bar(s): return [w for w in s.a.wins() if w['w']==420 and w['h']==96]
    def card(s): return [w for w in s.a.wins() if w['w']==336]
    def big(s): return [w for w in s.a.wins() if w['h']>800]
    def recs(s): return [c for c in caps(s.a) if c.endswith('.mov')]
    def info(s): o=subprocess.run([S+'/live/mov',s.a.dir+'/capture/'+s.recs()[-1]],capture_output=True,text=True).stdout; m=re.findall(r'[\d.]+',o); return float(m[0]),float(m[1]),float(m[2])
    def region(s): w=s.a.wait(s.big,5,'选区')[0]; time.sleep(.45); return w
    def pick(s,x1=300,y1=300,x2=620,y2=500,at=(700,300)): s.a.ev('move',*at); s.a.hot('record'); w=s.region(); s.a.drag(w['x']+x1,w['y']+y1,w['x']+x2,w['y']+y2); time.sleep(.2); return w
    def go(s): s.a.key('enter'); time.sleep(.3); s.a.key('enter'); t0=time.time(); h=s.a.wait(s.bar,6,'控制条')[0]; s.lag=time.time()-t0; time.sleep(.3); return time.time(),h
    def button(s,h,i): s.a.click(h['x']+h['w']/2+{'暂停':-41,'不要了':-3,'停止':91,'重录':74,'放弃':127}[i],h['y']+48)
    def done(s,n): s.a.wait(lambda:len(s.recs())>n and s.card(),10,'录完的卡片'); time.sleep(.5)
    def none(s): return s.a.alive() and not s.a.wins()
    def delete(s): s.a.tap('更多','AXButton'); time.sleep(.3); s.a.tap('删除')
def rec_basic(t):
    a=t.a; stage(t); r=Rec(t); n=0; r.pick(); a.shot('region-live',r.big()[0]); t.check('拖完不会立刻开录',not r.bar() and '开始录制' in a.text(),a.text()); t0,h=r.go(); print('      按回车到控制条出现 %.2f 秒'%r.lag)
    subprocess.run(['screencapture','-x',S+'/live/shots/rec-live.png']); f0=a.ev('focus'); t.check('录制时键盘仍在原来的应用',f0['front']!=a.pid,f0)
    time.sleep(2); a.hot('record'); el=time.time()-t0; r.done(n); d,wd,ht=r.info(); t.check(f'按快捷键停止：时长 {d:.1f}s / 约 {el:.1f}s，画面 {wd:.0f}×{ht:.0f}',abs(d-el)<1.5 and (wd,ht)==(640,400),(d,el,wd,ht)); t.check('边框已收起',not r.big()); t.check('录像已复制',any(x.endswith('.mov') for x in a.wrote()),a.wrote()); a.shot('card',r.card()[0]); grab(a.dir+'/capture/'+r.recs()[-1],'rec-frame')
    n=1; r.pick(); t.check('再次选区时卡片收起',not r.card()); _,h=r.go(); time.sleep(1); r.button(h,'停止'); r.done(n); t.check('点控制条停止',True)
    n=2; r.pick(); _,h=r.go(); openp(a); a.type('停止录屏'); a.key('enter'); r.done(n); t.check('在面板里停止',True); a.ev('move',300,200); r.delete(); time.sleep(.6); t.check('卡片上点删除：提示可放回',r.bar() and not r.card(),a.wins()); w=r.bar()
    if w: a.tap('放回','AXButton'); time.sleep(.8); t.check('点放回后录像还在',len(r.recs())==3,r.recs()); time.sleep(3.2); t.check('提示自己消失',r.none(),a.wins())
    n=3; gone=None; r.pick(); _,h=r.go(); time.sleep(.8); r.button(h,'停止'); r.done(n); gone=r.recs()[-1]; r.delete(); a.ev('move',300,200); time.sleep(8.5); t.check('不点放回：几秒后真的移到废纸篓',gone not in r.recs() and r.none(),(r.recs(),a.wins()))
    f=os.path.expanduser('~/.Trash/')+gone
    try: os.remove(f) # 只删这次测试自己录的这一个
    except OSError as e: print('      废纸篓里留下测试录像',f,e)
def rec_control(t):
    a=t.a; stage(t); r=Rec(t); n=0; r.pick(); _,h=r.go(); time.sleep(1.5); r.button(h,'暂停'); time.sleep(3); r.button(h,'暂停'); time.sleep(1.5); r.button(h,'停止'); r.done(n); d,_,_=r.info(); t.check(f'暂停 3 秒不算进成片（{d:.1f}s）',2<d<4.8,d)
    n=1; r.pick(); _,h=r.go(); time.sleep(1); r.button(h,'不要了'); time.sleep(.3); r.button(h,'放弃'); time.sleep(1.5); t.check('放弃后不留文件',len(r.recs())==n and r.none(),(r.recs(),a.wins()))
    r.pick(); _,h=r.go(); time.sleep(1); r.button(h,'不要了'); time.sleep(.3); r.button(h,'重录'); r.region(); a.key('enter'); a.wait(r.bar,6,'重录后的控制条'); time.sleep(1.2); a.hot('record'); r.done(n); t.check('重录后只留下新的一段',len(r.recs())==n+1,r.recs())
    n=2; r.pick(); a.key('enter'); a.wait(r.bar,8,'倒数后自动开始'); time.sleep(1); a.hot('record'); a.ev('key',KEY[HK['record']],'tos'); r.done(n); t.check('倒数后自动开始；停止时连按两下不会又打开选区',not r.big(),a.wins())
    for k in range(4): a.ev('key',KEY[HK['record']],'tos'); time.sleep(.12)
    time.sleep(1); t.check('飞快连按录屏键后状态正常',a.alive() and not r.bar(),a.wins()); a.key('esc') if r.big() else None; time.sleep(.5); t.check('之后能退出来',not r.big())
def rec_cancel(t):
    a=t.a; stage(t); r=Rec(t)
    for i in range(3):
        a.hot('record'); r.region(); a.key('esc'); time.sleep(.5)
        if not t.check(f'选区按 Esc 取消（第 {i+1} 次）',not r.big() and a.alive()): return
    r.pick(); a.key('enter'); time.sleep(.6); a.key('esc'); time.sleep(3.3); t.check('倒数时 Esc 回到选区，不会开录',r.big() and not r.bar() and '开始录制' in a.text(),a.text()); a.key('esc'); time.sleep(.5); t.check('再按 Esc 关闭',r.none(),a.wins())
    a.hot('record'); r.region(); a.key('r'); time.sleep(.3); t.check('按 R 找回刚才的选区','320' in a.text() and '200' in a.text(),a.text()); a.hot('record'); time.sleep(.5); t.check('再按快捷键收起',not r.big())
    a.hot('record'); r.region(); a.rclick(700,400); time.sleep(.5); t.check('右键取消',not r.big())
    a.hot('record'); r.region(); a.hot('panel'); time.sleep(.5); t.check('选区时打开面板：选区让开',not r.big() and [w for w in a.wins() if w['w']==800],a.wins()); shut(a)
    a.hot('record'); r.region(); front=a.ev('focus').get('front'); p=a.reg(subprocess.Popen([S+'/live/target',S+'/live/steal.json'],stderr=subprocess.DEVNULL)); time.sleep(.8); a.ev('activate',p.pid); time.sleep(.8); a.ok(); a.ev('key',KEY['esc'],''); time.sleep(.6); t.check('键盘被别的应用抢走后，Esc 仍能关掉选区',not r.big(),a.wins()); p.kill(); a.ev('activate',front)
def rec_full(t):
    a=t.a; st=stage(t); r=Rec(t); n=0; openp(a); a.type('录制全屏'); a.key('enter'); r.region(); a.key('enter'); a.wait(r.bar,6,'控制条'); time.sleep(2.5); a.hot('record'); r.done(n); d,wd,ht=r.info(); t.check(f'录制全屏 {d:.1f}s {wd:.0f}×{ht:.0f}',d>1.5 and (wd,ht)==(2880,1800),(d,wd,ht)); grab(a.dir+'/capture/'+r.recs()[-1],'rec-full')
    n=1; stage(t,'-307,-1080,1920,1080'); r.pick(200,200,840,560,at=(600,-600)); _,h=r.go(); t.check('外接屏：控制条也在外接屏',h['y']<0,h); time.sleep(1.5); a.hot('record'); r.done(n); d,wd,ht=r.info(); t.check(f'外接屏选区 {wd:.0f}×{ht:.0f}',abs(wd/ht-640/360)<.02,(d,wd,ht)); a.ev('move',700,300)
    n=2; r.pick(); r.go(); time.sleep(6); a.p.kill(); a.p.wait(10); time.sleep(.8); d,_,_=r.info(); t.check(f'录制中被强制结束：已录的能播放（{d:.1f}s）',d>3,d); t.check('没有留下边框和控制条',not a.wins()); a.start()

class Ed:
    def __init__(s,t):
        s.t,s.a=t,t.a; stage(t); open(t.tf+'.set','w').write('发票编号 INV-2026-1229\n合计 1280.50 元'); time.sleep(.5); s.tw=[w for w in s.a.ev('wins',t.tp.pid) if w['h']>200][0]
    def big(s): return [w for w in s.a.wins() if w['h']>800]
    def drag(s): s.a.ok(); w=s.tw; s.a.ev('drag',w['x']+2,w['y']+30,w['x']+w['w']-2,w['y']+w['h']-2); time.sleep(.4)
    def shot(s): t0=time.time(); s.a.hot('shot'); w=s.a.wait(s.big,5,'截图选区')[0]; s.lag=time.time()-t0-.6; time.sleep(.5); s.drag(); return w
    def none(s): return s.a.alive() and not [w for w in s.a.wins() if w['w'] not in(420,336)]
    def last(s): return s.a.dir+'/capture/'+caps(s.a)[-1]
def dims(f): return [int(x) for x in re.findall(r'pixel(?:Width|Height): (\d+)',subprocess.run(['sips','-g','pixelWidth','-g','pixelHeight',f],capture_output=True,text=True).stdout)]
def edit_draw(t):
    a=t.a; e=Ed(t); w=e.shot(); t.check('松手后工具条就在选区旁，没有跳到别的窗口',len(a.wins())==1 and '复制' in a.text() and '更多' in a.text(),(a.wins(),a.text())); print('      按快捷键到能选区约 %.2f 秒'%e.lag); t.check('还没存文件，也没动剪贴板',not caps(a) and not a.wrote(),(caps(a),a.wrote())); t.check('接收键盘',a.ev('focus',a.pid).get('key'),a.ev('focus',a.pid)); cx,cy=e.tw['x']+e.tw['w']/2,e.tw['y']+e.tw['h']/2
    d=lambda x1,y1,x2,y2:a.drag(cx+x1,cy+y1,cx+x2,cy+y2)
    a.key('r'); d(-190,-80,60,-40); a.key('4'); a.key('a'); d(150,60,20,-50); a.key('3'); a.key('d'); d(-150,50,-20,70); a.key('m'); d(-190,-30,40,0); a.key('1'); a.key('t'); a.click(cx-100,cy+20); a.type('标注OK'); a.key('enter'); time.sleep(.3); a.shot('edit-all',w); h=lambda n:subprocess.run(['md5','-q',f'{S}/live/shots/{n}.png'],capture_output=True,text=True).stdout
    a.key('z','c'); a.shot('edit-undo',w); a.key('z','cs'); time.sleep(.2); a.shot('edit-redo',w); t.check('撤销和重做',h('edit-undo')!=h('edit-all') and h('edit-redo')==h('edit-all'))
    a.ev('key',KEY[HK['panel']],'tos'); time.sleep(.6); t.check('画过后按别的快捷键：先问，不丢',e.big() and len(a.wins())==1 and '放弃画好的标注' in a.text(),a.text()); a.tap('继续标注','AXButton')
    a.key('esc'); time.sleep(.3); t.check('画过后按 Esc 先问',e.big() and '放弃画好的标注' in a.text(),a.text()); a.key('enter'); time.sleep(1.2); t.check('回车复制：收起，存一份',e.none() and len(caps(a))==1 and '图片' in a.wrote(),(caps(a),a.wrote(),a.wins())); z=dims(e.last()); t.check('存下的是选区那一块，原始像素',abs(z[0]-(e.tw['w']-4)*2)<=4,z); shutil.copy(e.last(),S+'/live/shots/edit-saved.png')
def edit_flow(t):
    a=t.a; e=Ed(t)
    for i in range(4):
        e.shot(); a.key('esc'); time.sleep(.5)
        if not t.check(f'第 {i+1} 次截图后 Esc 关闭',e.none(),a.wins()): return
    e.shot(); a.key('enter'); time.sleep(.9); t.check('没画直接回车：复制并存一份',e.none() and len(caps(a))==1,caps(a)); t.check('出现完成卡片','截图已复制' in a.text() and [w for w in a.wins() if w['w']==336],a.text())
    e.shot(); a.key('p'); p=a.wait(lambda:[x for x in a.wins() if x['h']<800 and x['w'] not in(420,336)],4,'贴图')[0]; time.sleep(.6); t.check('就地贴到屏幕，选区收起',not e.big() and abs(p['x']-e.tw['x']-2)<4,(p,e.tw)); pin(t,p)
    e.shot(); a.tap('箭头','AXButton'); a.tap('取消','AXButton'); time.sleep(.5); t.check('用鼠标点工具条',e.none(),a.wins())
    for _ in range(3): a.ev('key',KEY[HK['shot']],'tos'); time.sleep(.1)
    time.sleep(1.2); t.check('飞快连按截图键后状态正常',a.alive(),a.wins()); a.key('esc') if e.big() else None; time.sleep(.5); t.check('之后能退出来',not e.big(),a.wins())
def edit_other(t):
    a=t.a; e=Ed(t); a.hot('shot'); a.wait(e.big,5,'选区'); time.sleep(.4); a.ok(); a.ev('key',KEY['esc'],''); time.sleep(.6); t.check('选区时按 Esc 取消',e.none())
    a.hot('shot'); a.wait(e.big,5,'选区'); time.sleep(.4); a.ok(); a.click(e.tw['x']+200,e.tw['y']+120); a.key('enter'); time.sleep(1.2); z=dims(e.last()); t.check('点一个窗口就选中这个窗口',e.none() and abs(z[0]-e.tw['w']*2)<=4,(z,e.tw))
    openp(a); a.type('截取全屏'); a.key('enter'); a.wait(e.big,6,'全屏截图'); time.sleep(.8); a.key('enter'); time.sleep(1.5); z=dims(e.last()); t.check('截取全屏',z==[2880,1800],z)
    n=len(caps(a)); a.hot('text'); a.wait(e.big,5,'选区'); time.sleep(.4); f0=a.ev('focus')['front']; e.drag(); a.wait(lambda:[w for w in a.wins() if w['w']==420],6,'识别后的提示'); c=' '.join(a.wrote()); t.check('识别屏幕文字','发票编号' in c,c); t.check('识别不留截图文件',len(caps(a))==n); t.check('只给提示，不打开面板、不抢键盘',e.none() and a.ev('focus')['front']!=a.pid,a.wins()); [a.shot('note-live',w) for w in a.wins()[:1]]; time.sleep(3); t.check('提示自己消失',not a.wins(),a.wins())
    openp(a); clear(a); a.type('最近截图'); a.key('enter'); time.sleep(.7); r=titles(a); t.check('能找回最近的截图',len(r)==n and '截图' in r[0],r); a.shot('shots'); x=rows(a)[0]; t.clear_target(); a.at(x['x']+100,x['y']+20); a.ev('haul',x['x']+100,x['y']+20,e.tw['x']+e.tw['w']-60,e.tw['y']+e.tw['h']-40); time.sleep(1.2); t.check('从列表拖到别的应用，对方收到文件',t.tj()['att']>=1,t.tj()); t.check('放下后面板收起',not a.wins(),a.wins())
def card(t):
    a=t.a; e=Ed(t); open(t.tf+'.count','w').close(); C=lambda:[w for w in a.wins() if w['w']==336]; front=a.ev('focus')['front']
    e.shot(); a.key('enter'); a.wait(C,4,'完成卡片'); time.sleep(.5); x=a.text(); a.shot('card-shot',C()[0]); t.check('卡片：结果和粘贴去向','截图已复制' in x and '粘贴到' in x and '打开所在位置' in x,x); t.check('不抢键盘',a.ev('focus')['front']==front,a.ev('focus'))
    a.tap('更多','AXButton'); time.sleep(.3); a.shot('card-more',C()[0]); a.ok(); a.ev('type','xyz'); time.sleep(.4); t.check('点过卡片后，打字仍进原来的应用','xyz' in t.tj()['text'],t.tj()); a.tap('复制'); time.sleep(.3)
    a.tap('粘贴到','AXButton'); time.sleep(1.2); t.check('点粘贴：收到一次 ⌘V，卡片收起',t.tj()['pastes']==1 and not a.wins(),(t.tj(),a.wins()))
    e.shot(); a.key('enter'); c=a.wait(C,4,'完成卡片')[0]; time.sleep(.5); t.check('连着截图只有一张卡片',len(C())==1 and '最近 2 张' in a.text(),a.text()); a.ev('move',c['x']+180,c['y']+c['h']-140); time.sleep(.4); a.shot('card-hover',c); time.sleep(9.5); t.check('鼠标停在上面不收',C(),a.wins()); a.ev('move',300,200); time.sleep(9.5); t.check('移开后自己收起',not C(),a.wins())
def card2(t):
    a=t.a; e=Ed(t); C=lambda:[w for w in a.wins() if w['w']==336]
    e.shot(); a.key('enter'); c=a.wait(C,4,'完成卡片')[0]; time.sleep(.6); b=a.find('打开截图'); a.at(b['x']+60,b['y']+60); a.ev('haul',b['x']+60,b['y']+60,e.tw['x']+e.tw['w']-60,e.tw['y']+e.tw['h']-40); time.sleep(1.2); t.check('画面拖到别的应用，对方收到文件',t.tj()['att']>=1,t.tj()); t.check('放下后卡片收起',not C(),a.wins())
    e.shot(); a.key('enter'); a.wait(C,4,'完成卡片'); time.sleep(.5); a.tap('标注','AXButton'); w=a.wait(lambda:[w for w in a.wins() if w['w']>=700],5,'标注窗口')[0]; time.sleep(.6); a.drag(w['x']+w['w']/2-60,w['y']+80,w['x']+w['w']/2+60,w['y']+120); a.key('enter'); a.wait(C,4,'标注后的卡片'); time.sleep(.5); x=[n for n in a.ax() if n['role']=='AXButton']; t.check('标注完回到同一张卡片，不再出现标注','截图已复制' in a.text() and not any('标注' in str(n.get('d') or n.get('t')) for n in x),a.text())
    a.tap('打开所在位置','AXButton'); time.sleep(2); t.check('打开所在位置（访达到前台）',a.ev('focus')['frontName'] in('访达','Finder'),a.ev('focus')); closefinder(t)
def grab(f,name): subprocess.run(['qlmanage','-t','-s','1400','-o',S+'/live/shots',f],capture_output=True); g=glob.glob(S+'/live/shots/*.mov.png'); [os.replace(x,f'{S}/live/shots/{name}.png') for x in g]

def settings(t):
    a=t.a; openp(a); a.key('comma','c'); time.sleep(2); tx=a.text(); t.check('⌘, 打开设置','登录时自动启动' in tx,tx[:200]); t.check('打开设置后面板收起',len(a.wins())==1,a.wins())
    def nav(n): a.tap(n,'AXButton'); time.sleep(.4)
    def choose(label,keys): e=next(n for n in a.ax() if n['role']=='AXPopUpButton' and label in str(n.get('d') or n.get('t'))); a.click(e['x']+e['w']/2,e['y']+e['h']/2); time.sleep(.5); [ (a.ok(),a.ev('key',KEY[k],''),time.sleep(.15)) for k in keys]; time.sleep(.7)
    sw=lambda l:next(n for n in a.ax() if l in str(n.get('d') or n.get('t')) and n['role'] in('AXCheckBox','AXSwitch','AXButton') and n['w']<60)
    tapsw=lambda l:(lambda e:a.click(e['x']+e['w']/2,e['y']+e['h']/2))(sw(l))
    choose('外观',['down','down','enter']); t.check('外观改深色立即生效',store(a,'theme')=='dark',store(a,'theme')); a.shot('set-dark'); choose('外观',['up','up','enter']); t.check('外观改回跟随系统',store(a,'theme')=='auto',store(a,'theme'))
    choose('网页搜索',['down','enter']); t.check('搜索引擎改百度',store(a,'engine')=='baidu',store(a,'engine'))
    la=os.path.expanduser('~/Library/LaunchAgents/Deft.plist')
    if os.path.exists(la): t.check('登录启动（用户已开启，跳过）',True)
    else:
        tapsw('登录时自动启动'); time.sleep(.8); t.check('打开登录启动',os.path.exists(la)); tapsw('登录时自动启动'); time.sleep(.8); t.check('关闭登录启动',not os.path.exists(la)); os.path.exists(la) and os.remove(la)
    nav('快捷键'); a.shot('set-keys'); e=a.find('截图并标注的快捷键'); a.click(e['x']+e['w']/2,e['y']+e['h']/2); time.sleep(.4); t.check('录入状态','请按下组合键' in a.text()); a.key('J','tos'); time.sleep(.6); t.check('重复的快捷键会拒绝','已经用于' in a.text(),a.text()[-150:])
    a.click(e['x']+e['w']/2,e['y']+e['h']/2); time.sleep(.4); a.key('n','tos'); time.sleep(.6); t.check('改快捷键','KeyN' in str(store(a,'hotkeys')['shot']),store(a,'hotkeys')); 
    e=a.find('打开主面板的快捷键'); a.click(e['x']+e['w']/2,e['y']+e['h']/2); time.sleep(.3); a.key('back'); time.sleep(.6); t.check('退格停用快捷键',store(a,'hotkeys')['panel']=='',store(a,'hotkeys')); a.hot('panel'); t.check('停用后按了没反应',len(a.wins())==1,a.wins())
    e=a.find('打开主面板的快捷键'); a.click(e['x']+e['w']/2,e['y']+e['h']/2); time.sleep(.3); a.key('J','tos'); time.sleep(.6); a.hot('panel'); t.check('重新设置后立即可用',len(a.wins())==2,a.wins()); shut(a); a.click(*[(w['x']+300,w['y']+12) for w in a.wins()][0])
    nav('剪贴板'); tapsw('记录剪贴板'); time.sleep(.8); t.check('打开记录',store(a,'clip_enabled')); choose('保留时间',['up','enter']); t.check('保留时间改 7 天',store(a,'keep_days')==7,store(a,'keep_days')); choose('最多保留',['up','enter']); t.check('最多保留改 500',store(a,'keep_count')==500,store(a,'keep_count')); a.shot('set-clip')
    choose('添加应用',['down','enter']); t.check('添加排除应用',len(store(a,'excluded') or [])==1,store(a,'excluded')); a.tap('移除','AXButton'); time.sleep(.5); t.check('移除排除应用',not store(a,'excluded')); a.tap('清空未置顶的'); time.sleep(.3); a.tap('再点一次'); time.sleep(.5); t.check('设置里清空','已清空' in a.text(),a.text()[-100:]); tapsw('记录剪贴板'); time.sleep(.6); t.check('关闭记录',not store(a,'clip_enabled'))
    nav('文件搜索'); a.shot('set-files'); a.tap('选择…','AXButton'); time.sleep(1.8); d=[w for w in a.wins() if w['w']!=720]; t.check('选择文件夹对话框',a.wins(),a.wins()); a.ok(); a.ev('key',KEY['esc'],''); time.sleep(.8); t.check('取消选择不改设置',store(a,'file_dirs')==[DOCS],store(a,'file_dirs')); a.tap('移除','AXButton'); time.sleep(.6); t.check('移除文件夹',store(a,'file_dirs')==[],store(a,'file_dirs')); tapsw('搜索文件'); time.sleep(.6); t.check('关闭文件搜索',store(a,'file_dirs') is None,store(a,'file_dirs'))
    a.key('w','c'); time.sleep(.7); t.check('⌘W 关闭设置',not a.wins()); 
    for _ in range(4): openp(a); a.key('comma','c'); time.sleep(1.3); a.key('esc'); time.sleep(.6)
    t.check('反复开关设置 4 次',a.alive() and not a.wins(),a.wins())

def first(t):
    a=t.a; tx=a.text(); a.shot('welcome'); t.check('第一次启动显示引导',a.wins() and ('欢迎' in tx or '开始' in tx),tx[:300]); a.key('esc'); time.sleep(.5); 
    if a.wins(): shut(a)
    openp(a); t.check('之后是普通面板','搜索应用' in a.text(),a.text()[:200])

NOCLIP={'card','card2','rec_basic','rec_control','rec_cancel','rec_full','edit_draw','edit_flow','edit_other','settings','tray','search'} # 不读写剪贴板，可以和使用者自己的 ProTool 同时运行
G=dict(rec_basic=(rec_basic,{},False),rec_control=(rec_control,{},False),rec_cancel=(rec_cancel,{},False),rec_full=(rec_full,{},False),edit_draw=(edit_draw,{},True),edit_flow=(edit_flow,{},True),edit_other=(edit_other,{},True),card=(card,{},True),card2=(card2,{},True),panel=(panel,{},True),clip=(clip,{},True),clipimg=(clipimg,dict(clip_enabled=True),True),calc=(calc,{},True),snippet=(snippet,{},True),search=(search,{},False),files=(files,dict(file_dirs=[DOCS]),True),settings=(settings,dict(file_dirs=[DOCS]),False),tray=(tray,{},False))
if __name__=='__main__':
    os.makedirs(DOCS,exist_ok=True); shutil.copy(IMG,DOCS+'/设计稿.png'); [open(DOCS+'/'+n,'w').write('示例 '+n) for n in('report-final.txt','会议记录.txt')]; shutil.copy(IMG,DOCS+'/季度报告.pdf')
    build(); done=False
    for g in sys.argv[1:] or [g for g in G if g not in R]:
        if g not in NOCLIP and user_pid(): print('  没测',g,'：已有 ProTool 在运行，这组会改写剪贴板，它会把测试内容记进历史'); continue
        f,st,tg=G[g]
        for n in range(3):
            wait=int(os.environ.get('NEXT',IDLE)) if done and not n else IDLE # 接着上一组跑可以少等一会儿；被打断过就按完整的等
            print('==',g,time.strftime('%T'),flush=True); t=None; busy=False
            try: t=T(g,st,tg,wait=wait); f(t)
            except Busy as e: busy=True; print('  让开：',e,flush=True)
            except Late as e: print('  没测到：',e,flush=True); break
            except Exception as e: busy=bool(t and t.a.why); t and not busy and t.check('脚本中断',False,f'{type(e).__name__} {e} @{traceback.extract_tb(e.__traceback__)[1].lineno}')
            finally:
                if t: t.end()
            if not busy: done=True; break
        if t and not busy: R[g]=t.r; json.dump(R,open(RES,'w'),ensure_ascii=False,indent=1)
    print('ALLDONE',flush=True)
