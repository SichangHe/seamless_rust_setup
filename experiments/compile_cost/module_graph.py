import re,sys,pathlib,collections
s=pathlib.Path('src');mods={p.stem for p in s.glob('*.rs')}|{p.name for p in s.iterdir() if p.is_dir()}
mods-={'main'};n=collections.Counter();g=collections.defaultdict(set)
for p in s.rglob('*.rs'):
    r=p.relative_to(s).parts[0].removesuffix('.rs');t=p.read_text();n[r]+=t.count('\n')
    t=re.sub(r'//.*','',t)
    for m in re.findall(r'(?:crate|super)::(\w+)',t):
        if m in mods and m!=r:g[r].add(m)
    for b in re.findall(r'(?:crate|super)::\{(.*?)\};',t,re.S):
        for m in re.findall(r'\w+',b):
            if m in mods and m!=r:g[r].add(m)
# SCC
idx={};low={};st=[];out=[]
sys.setrecursionlimit(9999)
def v(x):
    idx[x]=low[x]=len(idx);st.append(x)
    for y in g[x]:
        if y not in idx:v(y);low[x]=min(low[x],low[y])
        elif y in st:low[x]=min(low[x],idx[y])
    if low[x]==idx[x]:
        c=[]
        while True:
            y=st.pop();c.append(y)
            if y==x:break
        out.append(c)
for m in sorted(n):
    if m not in idx:v(m)
for c in out:
    d=set().union(*(g[x] for x in c))-set(c);print(sum(n[x] for x in c),sorted(c),'->',sorted(d))
print('---- edges in the big group, uses per edge')
big=max(out,key=len);cnt=collections.Counter()
for p in s.rglob('*.rs'):
    r=p.relative_to(s).parts[0].removesuffix('.rs')
    if r not in big:continue
    t=re.sub(r'//.*','',p.read_text())
    for m in re.findall(r'(?:crate|super)::(\w+)',t):
        if m in big and m!=r:cnt[r,m]+=1
for x in sorted(big):print(x,n[x],{b:c for (a,b),c in cnt.items() if a==x})
