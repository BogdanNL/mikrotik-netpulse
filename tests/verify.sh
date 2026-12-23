#!/bin/sh
set -eu
docker run --rm --network none --read-only -i -v mikrotik-stats_stats:/data:ro python:3-alpine python3 - <<'PY'
import sqlite3,datetime,collections
db=sqlite3.connect('file:/data/stats.sqlite?mode=ro',uri=True)
rows=db.execute("select at,rx,tx,down,up,quality,previous,uptime from samples order by at").fetchall()
print('integrity',db.execute('pragma quick_check').fetchone()[0],'samples',len(rows),collections.Counter(r[5] for r in rows))
assert all(a[0]==b[6] for a,b in zip(rows,rows[1:]))
best=chunk=[]
for r in rows:
 if r[5]!='ok':chunk=[]
 chunk.append(r)
 if len(chunk)>len(best):best=chunk
def stamp(row):return datetime.datetime.fromtimestamp(row[0]/1000,datetime.timezone.utc).isoformat()
print('continuous',len(best),stamp(best[0]),stamp(best[-1]))
for i,k in enumerate(['rx','tx'],1):
 s=sum(int(row[i+2]) for row in best[1:])
 delta=int(best[-1][i])-int(best[0][i])
 print(k,int(best[0][i]),int(best[-1][i]),delta,s,'diff',delta-s)
 assert delta==s
print('uptime',best[0][-1],best[-1][-1])
PY
