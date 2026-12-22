#!/usr/bin/env bash
# 進度版，公開摘要；完整版在專案內（2026-12-22）。preview.27 還沒有最後提交，這支工具之後還會改。
# 第二席重算「這次不跑」那一堆（R39），整合串 12-22，r5（r2–r4 改的見 METHOD.md；r5 把「走訪資料夾」分成讀到自己套件以外的（一律先跑）和只在自己套件裡的（照讀到的檔判））。不用 Python；進度版放在 repo 的 docs/swap-preview27/recalc。
# 用法：recalc.sh <起點提交> <要判的提交> <輸出夾> [repo 路徑] [永遠重清單 json]
# 只用 aib-xtask knife-spec --list 拿編號和刀的位置；刀的內容、產品檔、測試檔自己從 git 讀。
# 判不了的一律「先跑」。
set -euo pipefail
BASE=$1; HEAD=$2; OUT=$3; REPO=${4:?第 4 個參數：repo 的路徑}; HEAVY=${5:-}
mkdir -p "$OUT"; cd "$REPO"
BASE=$(git rev-parse "$BASE^{commit}"); HEAD=$(git rev-parse "$HEAD^{commit}")
WB=$OUT/wt-base; WH=$OUT/wt-head
for p in "$WB:$BASE" "$WH:$HEAD"; do d=${p%%:*}; c=${p##*:}
  if [ -d "$d" ]; then git -C "$d" checkout -q --detach "$c"; else git worktree add -q --detach "$d" "$c"; fi; done
X=${AIB_XTASK:?設 AIB_XTASK 為 aib-xtask 執行檔（任一個 xtask 沒改過的建置）}
( cd "$WH" && "$X" knife-spec --list ) > "$OUT/list-head.txt" 2> "$OUT/list-head.err"
( cd "$WB" && "$X" knife-spec --list ) > "$OUT/list-base.txt" 2> "$OUT/list-base.err"
git diff --name-only "$BASE" "$HEAD" > "$OUT/changed.txt"
# 每個 crate 的套件名與資料夾
for t in "$WH"/crates/*/Cargo.toml "$WH"/xtask/Cargo.toml; do
  n=$(awk -F'"' '/^\[package\]/{p=1} p&&/^name *=/{print $2; exit}' "$t"); d=${t#"$WH"/}; echo -e "$n\t${d%/Cargo.toml}"; done > "$OUT/pkgdir.tsv"
# 函式名 → 檔案
( cd "$WH" && grep -rnoE --include=*.rs '\bfn [A-Za-z_0-9]+' crates xtask | awk -F: '{sub(/^fn /,"",$3); print $1"\t"$3}' ) | sort -u > "$OUT/fnidx.tsv"
# 每把刀所在的刀檔裡提到的路徑：.sh 讀整個檔（不含註解行，涵蓋輔助函式）；其他檔（工作流程）只讀那把刀到下一把刀之間
awk -F'\t' 'NF>=5 && $4 ~ /:[0-9]+$/' "$OUT/list-head.txt" > "$OUT/k.tsv"
cut -f4 "$OUT/k.tsv" | sed 's/:[0-9]*$//' | sort -u > "$OUT/kfiles.txt"
: > "$OUT/kpaths.tsv"; : > "$OUT/kpkgs.tsv"
PATHRE='(crates|xtask|scripts|apps|docs|migrations|\.github)/[A-Za-z0-9_./@+-]+'
while read -r f; do
  if [[ $f == *.sh ]]; then
    paths=$(grep -v '^\s*#' "$WH/$f" | grep -oE "$PATHRE" | sort -u | tr "\n" " " || true)
    pk=$(grep -v '^\s*#' "$WH/$f" | grep -oE -- '-p [A-Za-z0-9_-]+' | awk '{print $2}' | sort -u | tr "\n" " " || true)
    awk -F'\t' -v f="$f" -v P="$paths" -v K="$pk" '{split($4,a,":")} a[1]==f {print $1"\t"P; print $1"\t"K > "/dev/stderr"}' "$OUT/k.tsv" >> "$OUT/kpaths.tsv" 2>> "$OUT/kpkgs.tsv"
  else
    awk -F'\t' -v f="$f" '{n=split($4,a,":")} a[1]==f {print a[2]"\t"$1}' "$OUT/k.tsv" | sort -n > "$OUT/.lines"
    awk -F'\t' -v src="$WH/$f" -v re="$PATHRE" '
      BEGIN{while((getline l < src)>0) L[++n]=l}
      {ln[NR]=$1; id[NR]=$2} END{for(i=1;i<=NR;i++){e=(i<NR?ln[i+1]-1:ln[i]+60); if(e>ln[i]+60)e=ln[i]+60; p=""; k="";
        b=ln[i]; while(b>1 && L[b] !~ /^[ ]*- name:/) b--;
        for(j=b;j<=e;j++){s=L[j]; while(match(s,re)){p=p substr(s,RSTART,RLENGTH)" "; s=substr(s,RSTART+RLENGTH)}
          s=L[j]; while(match(s,/-p [A-Za-z0-9_-]+/)){k=k substr(s,RSTART+3,RLENGTH-3)" "; s=substr(s,RSTART+RLENGTH)}}
        print id[i]"\t"p; print id[i]"\t"k > "/dev/stderr"}}' "$OUT/.lines" >> "$OUT/kpaths.tsv" 2>> "$OUT/kpkgs.tsv"
  fi
done < "$OUT/kfiles.txt"
# 永遠重清單：核心套件、碰到就整組跑的套件、改了就全部跑的檔型
: > "$OUT/heavy-core.txt"; : > "$OUT/heavy-touched.txt"; : > "$OUT/heavy-all.txt"
if [ -n "$HEAVY" ]; then
  jq -r '.core|to_entries[]|.key+"\t"+.value' "$HEAVY" > "$OUT/heavy-core.txt"
  jq -r '.when_touched|to_entries[]|.key+"\t"+.value' "$HEAVY" > "$OUT/heavy-touched.txt"
  jq -r '.all_run_when_changed[]' "$HEAVY" > "$OUT/heavy-all.txt"
fi
# 送字與斜線指令、沙盒、登入、接力、開席：整合串自己列的檔（見 METHOD.md），改到就照 R39「全部先跑」
SENSITIVE="$(dirname "$0")/sensitive-files-r2.txt"
grep -vE '^\s*(#|$)' "$SENSITIVE" | awk '{print $1}' > "$OUT/sensitive.txt"
awk 'NR==FNR{s[$1]=1;next} {for(k in s) if($1==k || (k ~ /\/$/ && index($1,k)==1)){print $1; break}}' "$OUT/sensitive.txt" "$OUT/changed.txt" > "$OUT/sensitive-changed.txt"
# 主判斷
awk -F'\t' -v OUT="$OUT" '
  function issens(p,  k){ if(p in sv) return 1; for(k in svp) if(index(p,k)==1) return 1; return 0 }
  FILENAME==OUT"/sensitive.txt"{ if($1 ~ /\/$/) svp[$1]=1; else sv[$1]=1; next}
  FILENAME==OUT"/changed.txt"{ch[$1]=1; split($1,a,"/"); if(a[1]=="crates"){cr[a[2]]=1; if($1 !~ /\.rs$/ && $1 !~ /\/knives\//) data[a[2]]=1; if($1 ~ /\/tests\//) tst[a[2]]=1}; next}
  FILENAME==OUT"/list-base.txt"{inb[$1]=1; next}
  FILENAME==OUT"/pkgdir.tsv"{pd[$1]=$2; next}
  FILENAME==OUT"/fnidx.tsv"{fn[$2]=fn[$2] $1" "; next}
  FILENAME==OUT"/kpaths.tsv"{kp[$1]=$2; next}
  FILENAME==OUT"/kpkgs.tsv"{kk[$1]=$2; next}
  FILENAME==OUT"/heavy-core.txt"{split($1,a,"/"); core[$1]=1; next}
  FILENAME==OUT"/heavy-touched.txt"{split($1,a,"/"); g=($2=="整個套件")?"pkg:"a[1]"/"a[2]:$2; mem[$1]=g; if(ch[$1]) ht[g]=1; next}
  FILENAME==OUT"/sensitive-changed.txt"{sens=sens $1" "; next}
  FILENAME==OUT"/k.tsv"{
    id=$1; split($4,a,":"); kf=a[1]; t=$5; n=split(t,s,"::"); tn=s[n]; r=""; unk="";
    if(!(id in inb)) r=r "新刀;";
    if(ch[kf]) r=r "刀檔改過;";
    pc=0; sh=0; np=split(kp[id],P," "); for(i=1;i<=np;i++){q=P[i]; sub(/[.,;:)]+$/,"",q); if(issens(q) && !sh){r=r "敏感路徑整條都跑(" q ");"; sh=1} if(core[q]) r=r "永遠重核心(" q ");"; if((q in mem) && ht[mem[q]]) r=r "永遠重整組改過(" mem[q] ");"; if(q!=kf && ch[q] && !pc) {r=r "產品或測試檔改過(" q ");"; pc=1}}
    nk=split(kk[id],K," "); dirs=""; for(i=1;i<=nk;i++) if(K[i] in pd) dirs=dirs pd[K[i]]" ";
    if(nk==0 && kf ~ /^crates\//){split(kf,c,"/"); dirs="crates/"c[2]" "}
    if(dirs=="") unk=unk "認不出測哪個套件;";
    hit=0; tf=""; nf=split(fn[tn],F," "); nd=split(dirs,D," ");
    for(i=1;i<=nf;i++) for(j=1;j<=nd;j++) if(index(F[i],D[j]"/")==1){hit++; tf=tf F[i]" "; if(issens(F[i]) && !sh){r=r "敏感路徑整條都跑(" F[i] ");"; sh=1} if(ch[F[i]]) r=r "測試所在檔改過(" F[i] ");"}
    if(hit==0) unk=unk "找不到測試函式;";
    aibd=0; for(j=1;j<=nd;j++){split(D[j],c,"/"); g=c[1]"/"c[2]; if(c[2]=="aibd") aibd=1; if(data[c[2]]) r=r "套件資料檔改過("c[2]");"; if(tst[c[2]] && tf ~ /\/tests\//) r=r "共用測試夾改過("c[2]");"; if(hc[g]) r=r "永遠重核心(整個套件 "g");"; if(ht["pkg:"g]) r=r "永遠重整組改過(整個套件 "g");"}
    if($2 ~ /macos/ ) r=r "只能在Mac跑;";
    if(unk!="") r=r "判不了:" unk;
    print id"\t"$4"\t"t"\t"(r==""?"-":r)"\t"aibd"\t"tf
  }' "$OUT/changed.txt" "$OUT/list-base.txt" "$OUT/pkgdir.tsv" "$OUT/fnidx.tsv" "$OUT/kpaths.tsv" "$OUT/kpkgs.tsv" "$OUT/sensitive.txt" \
     "$OUT/heavy-core.txt" "$OUT/heavy-touched.txt" "$OUT/sensitive-changed.txt" "$OUT/k.tsv" > "$OUT/raw.tsv"
echo "raw: $(wc -l < "$OUT/raw.tsv") 把；刀單總數 $(grep -c . "$OUT/k.tsv")；送字等敏感檔改過: $(tr '\n' ' ' < "$OUT/sensitive-changed.txt")"
# 主程式（aibd）：說明第 4 點的定義（安全席還沒寫進開跑條件，照 R39 原文主程式是全部）。
# 自己的讀法：測試所在檔（整個檔，不只那個函式）寫到 crate::<改過的模組> 或 aibd::<改過的模組>，
# 或測試在 crates/aibd/tests/ 而那個檔會啟動整支 aibd（CARGO_BIN_EXE_aibd），就先跑。
grep -E '^crates/aibd/src/.*\.rs$' "$OUT/changed.txt" | sed -E 's#^crates/aibd/src/##; s#\.rs$##; s#/mod$##; s#/.*##' | sort -u > "$OUT/aibd-mods.txt"
awk -F'\t' '$5==1{n=split($6,T," "); for(i=1;i<=n;i++) if(T[i] ~ /^crates\/aibd\//) print T[i]}' "$OUT/raw.tsv" | sort -u > "$OUT/aibd-tfiles.txt"
re=$(paste -sd'|' "$OUT/aibd-mods.txt")
: > "$OUT/aibd-uses.tsv"
while read -r tf; do
  u=$(grep -oE "(crate|aibd)::($re)\b" "$WH/$tf" | sed -E 's/^(crate|aibd):://' | sort -u | tr '\n' ' ' || true)
  b=$(grep -lE 'CARGO_BIN_EXE_aibd|cargo_bin\("aibd"\)' "$WH/$tf" >/dev/null 2>&1 && [[ $tf == crates/aibd/tests/* ]] && echo yes || true)
  echo -e "$tf\t$u\t$b" >> "$OUT/aibd-uses.tsv"
done < "$OUT/aibd-tfiles.txt"
# r2：測試檔用 include_str!/include_bytes! 或字串寫到的檔（照測試檔所在夾、套件夾、repo 根三種解讀），改過就先跑
awk -F'\t' '{n=split($6,T," "); for(i=1;i<=n;i++) print T[i]}' "$OUT/raw.tsv" | sort -u > "$OUT/all-tfiles.txt"
: > "$OUT/tdata.tsv"
while read -r tf; do
  [ -f "$WH/$tf" ] || continue
  d=$(dirname "$tf"); c=$(echo "$tf" | awk -F/ '{print $1"/"$2}')
  hits=$(grep -oE 'include_(str|bytes)!\("[^"]+"\)|"[A-Za-z0-9_./-]+\.(rs|js|css|json|tsv|md|html|cjs|txt|toml|sh|yml|sb)"' "$WH/$tf" | grep -oE '"[^"]+"' | tr -d '"' | sort -u | while read -r p; do
      for cand in "$d/$p" "$c/$p" "$p"; do
        q=$(realpath -m --relative-to="$WH" "$WH/$cand" 2>/dev/null || true)
        grep -qxF -- "$q" "$OUT/changed.txt" && { echo "$q"; break; }
      done; done | sort -u | tr '\n' ' ' || true)
  [ -n "$hits" ] && echo -e "$tf\t$hits" >> "$OUT/tdata.tsv"
done < "$OUT/all-tfiles.txt"
# r4：測試在執行時才讀專案裡的檔（fs::read、read_to_string、read_dir、File::open、readFileSync、readdirSync，
# 或在專案裡跑 git/rg/grep/find）。分三類，以測試所在的整個檔判斷：
#   A（r5）讀到自己套件以外：同一行有 CARGO_MANIFEST_DIR 和 .. 或 parent()，或 git ls-files、"crates"、repo_root 這類寫法，又有讀檔、走訪或跑指令 ⇒ 先跑。只在自己套件裡走訪的，照 B 的方式看讀到的資料夾有沒有改。"../x" 這種字串不再算專案位置（r4 誤觸）
#   B 只讀固定的檔（寫到專案位置，又有讀檔）：檔名照套件夾、測試檔所在夾、repo 根解讀，有改 ⇒ 先跑；讀到資料夾就看底下有沒有改；一個專案裡的檔都解讀不出來 ⇒ 看不出讀什麼，先跑
#   C 沒寫到專案位置（多半只讀自己寫的暫存檔或 /proc、/etc 這類系統檔）⇒ 不因這條先跑
: > "$OUT/rt-class.tsv"
while read -r tf; do
  p="$WH/$tf"; [ -f "$p" ] || { echo -e "$tf\tU\t檔不在" >> "$OUT/rt-class.tsv"; continue; }
  root=$(grep -cE 'CARGO_MANIFEST_DIR|__dirname|current_dir\(\)|repo_root|workspace_root|git_root' "$p" || true)
  whole=$(awk '/CARGO_MANIFEST_DIR/ && (/\.\./ || /parent\(\)/){n++} /ls-files/{n++} /"crates"/{n++} /__dirname/ && /\.\.[^.]*\.\./{n++} /repo_root|workspace_root|git_root/{n++} END{print n+0}' "$p")
  rd=$(grep -cE 'read_dir|readdirSync|walk_dir|WalkDir|fn walk|ls-files' "$p" || true)
  rf=$(grep -cE 'read_to_string|fs::read\(|File::open|readFileSync|fs::read_link|include!\(' "$p" || true)
  cm=$(grep -cE 'Command::new\("(git|rg|grep|find)"' "$p" || true)
  if [ "$whole" -gt 0 ] && { [ "$rd" -gt 0 ] || [ "$cm" -gt 0 ] || [ "$rf" -gt 0 ]; }; then echo -e "$tf\tA\t讀到自己套件以外（整個專案或別的套件）" >> "$OUT/rt-class.tsv"; continue; fi
  if ! { [ "$root" -gt 0 ] && { [ "$rf" -gt 0 ] || [ "$rd" -gt 0 ]; }; }; then continue; fi
  c=$(echo "$tf" | awk -F/ '{print $1"/"$2}'); [[ $tf == xtask/* ]] && c=xtask; [[ $tf == apps/* ]] && c=$(dirname "$(dirname "$tf")"); d=$(dirname "$tf"); found=0; hit=""
  for lit in $(grep -oE '"[A-Za-z0-9_./-]+\.(rs|js|css|cjs|json|tsv|md|html|toml|sh|yml|sb|txt|sql)"|"(\.\./)*(src|tests|docs|crates|apps|scripts|xtask|dist|migrations)/[A-Za-z0-9_./-]*"' "$p" | tr -d '"' | sort -u); do
    for cand in "$c/$lit" "$d/$lit" "$lit"; do q=$(realpath -m --relative-to="$WH" "$WH/$cand")
      if [ -f "$WH/$q" ]; then found=1; grep -qxF -- "$q" "$OUT/changed.txt" && hit="$hit $q"; break
      elif [ -d "$WH/$q" ]; then found=1; m=$(grep -m1 -- "^$q/" "$OUT/changed.txt" || true); [ -n "$m" ] && hit="$hit $q/"; break; fi
    done
  done
  if [ -n "$hit" ]; then echo -e "$tf\tB\t讀的檔改過:$hit" >> "$OUT/rt-class.tsv"
  elif [ "$found" = 0 ]; then echo -e "$tf\tB?\t看不出讀什麼" >> "$OUT/rt-class.tsv"; fi
done < "$OUT/all-tfiles.txt"
# 最後的表：照說明定義的判定，和照 R39 原文的判定
awk -F'\t' -v OUT="$OUT" -v SENS="$(tr '\n' ' ' < "$OUT/sensitive-changed.txt")" -v LOCK="$(grep -cE '^(Cargo\.toml|Cargo\.lock)$' "$OUT/changed.txt" || true)" '
  FILENAME==OUT"/aibd-uses.tsv"{use[$1]=$2; bin[$1]=$3; next}
  FILENAME==OUT"/tdata.tsv"{td[$1]=$2; next}
  FILENAME==OUT"/rt-class.tsv"{rt[$1]=$2"(" $3 ")"; next}
  FILENAME==OUT"/heavy-core.txt"{core[$1]=1; next}
  { r=$4; if(r=="-") r="";
    n=split($6,T," "); for(i=1;i<=n;i++) if(td[T[i]]!="") r=r "測試讀的資料檔改過(" td[T[i]] ");";
    for(i=1;i<=n;i++) if(rt[T[i]]!="") r=r "測試執行時讀專案檔" rt[T[i]] ";";
    for(i=1;i<=n;i++){ if(core[T[i]]) r=r "測試在永遠重核心檔(" T[i] ");";
      if($5==1 && use[T[i]]!="") r=r "主程式:測試檔直接用到改過的模組(" use[T[i]] ");";
      if($5==1 && bin[T[i]]=="yes") r=r "主程式:會啟動整支aibd;" }
    v=(r=="")?"這次不跑":"先跑";
    s="先跑"; why="R39原文:";
    if(SENS!="") why=why "送字路或敏感檔改過(要安全席寫替代檢查);";
    if(LOCK>0) why=why "Cargo.toml/lock改過(永遠重清單草稿:全部跑;說明第3點待安全席);";
    if($5==1) why=why "主程式knife-affected答全部、開跑條件還沒寫方法;";
    why=why "成績檔沒查到(沒有可讀的成績,R39算先跑)";
    print $1"\t"$2"\t"$3"\t"v"\t"(r==""?"產品、測試、資料、永遠重、Mac 都沒碰到":r)"\t"s"\t"why }' \
  "$OUT/aibd-uses.tsv" "$OUT/tdata.tsv" "$OUT/rt-class.tsv" "$OUT/heavy-core.txt" "$OUT/raw.tsv" > "$OUT/body.tsv"
# r2：引擎讀不到的刀檔（刀的範圍裡，但 knife-spec 沒列到的檔）整個檔先跑；把數不知道，一檔一列
( cd "$WH" && { ls crates/*/knives/*.sh xtask/knives/*.sh 2>/dev/null; find scripts -name '*knives*.sh' -o -name '*knife*.sh' | sort; } ) | sort -u > "$OUT/kfiles-all.txt"
{ comm -23 "$OUT/kfiles-all.txt" "$OUT/kfiles.txt"; grep -oE '^# not converted.*: [^ ]+' "$OUT/list-head.txt" | sed 's/.*: //'; } | sort -u | while read -r u; do
  printf -- '-\t%s\t-\t先跑\t引擎讀不到（整個刀檔，把數未數）\t先跑\tR39原文:判不了算先跑\n' "$u"; done >> "$OUT/body.tsv"
{ printf '編號\t刀檔:行\t測試\t照說明定義\t理由\t照R39原文\t理由\n'; cat "$OUT/body.tsv"; } > "$OUT/recalc-$(git rev-parse --short=9 "$HEAD").tsv"
echo "照說明定義：$(awk -F'\t' '{c[$4]++} END{for(k in c) printf "%s %d  ", k, c[k]}' "$OUT/body.tsv")"
echo "照 R39 原文：$(awk -F'\t' '{c[$6]++} END{for(k in c) printf "%s %d  ", k, c[k]}' "$OUT/body.tsv")"
