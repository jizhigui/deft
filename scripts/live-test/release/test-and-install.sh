#!/bin/bash
# 真机测试打好的 Deft.app，全过才安装。等停手且未锁屏才测；用户一动就停，稍后重来，通过的不重测。
# 不读、不打印剪贴板内容；密码框由用户自己处理。
H=$(cd "$(dirname "$0")" && pwd); P=$H/../../..; W=$P/target/release-test; mkdir -p "$W"; cd "$W" || exit 5; W=$PWD
NEW=/Applications/Deft.app; OLD=/Applications/顺手.app; DATA=~/Library/Application\ Support/com.protool.launcher; REP=~/Library/Logs/DiagnosticReports
exec > >(tee -a "$W/log") 2>&1; echo "##### $(date)"
for t in keep win hit; do clang -fobjc-arc -framework Cocoa "$H/$t.m" -o $t || exit 5; done
mkdir -p Sink.app/Contents/MacOS; clang -fobjc-arc -framework AppKit "$H/sink.m" -o Sink.app/Contents/MacOS/sink || exit 5
printf '<?xml version="1.0"?><plist version="1.0"><dict><key>CFBundleExecutable</key><string>sink</string><key>CFBundleIdentifier</key><string>local.test.sink</string><key>CFBundleName</key><string>Sink</string><key>CFBundlePackageType</key><string>APPL</string></dict></plist>' > Sink.app/Contents/Info.plist; codesign -f -s - Sink.app 2>/dev/null
N=$W/Deft.app; rm -rf "$N"; ditto "$P/target/universal-apple-darwin/release/bundle/macos/Deft.app" "$N"; codesign --verify --deep --strict "$N" || { echo 包不对; exit 5; }
K=$W/ok-$(codesign -dvvv "$N" 2>&1 | sed -n 's/^CDHash=//p'); mkdir -p "$K"; B=$N/Contents/MacOS/pro-tool
idle() { ioreg -c IOHIDSystem -d 4 | awk '/"HIDIdleTime"/{print int($NF/1e9); exit}'; }
ready() { ! ioreg -n Root -d1 | grep -q '"CGSSessionScreenIsLocked"=Yes' && [ "$(idle)" -ge "$1" ] && ! ./win | grep -qiE "顺手|Deft|HapiGo|Loom|screencapture"; }
quiet() { until ready $1; do sleep 5; done; }
hold() { rm -f pipe; mkfifo pipe; ./keep < pipe & kp=$!; exec 9>pipe; sleep .3; }
free() { [ "$1" = drop ] && kill $kp; exec 9>&-; wait $kp 2>/dev/null; rm -f pipe; } # 用户动过就不放回，免得盖掉新复制的
start() { D=$(mktemp -d "$W/d.XXXX"); PROTOOL_SELFTEST=$1 PROTOOL_DATA_DIR=$D "$B" > "$D/log" 2>&1 & p=$!; }
fin() { for i in $(seq 1 $1); do kill -0 $p 2>/dev/null || break; sleep 1; done; kill $p 2>/dev/null && echo 超时; wait $p 2>/dev/null; cp "$D/log" "$W/$2.log"; rm -rf "$D"; }
group() { # 名称 自测 秒数 通过标志
  tries=0; until [ -f "$K/$2" ]; do quiet 180; echo "== $1 $(date +%T)"; hold; start $2; fin $3 $2
    if grep -qE "$4" $2.log; then touch "$K/$2"; echo 通过; free; else
      if [ "$(idle)" -lt 15 ]; then free drop; echo "用户在用电脑，稍后重来"; continue; fi
      free; grep -B1 失败 $2.log | head; tail -3 $2.log; tries=$((tries+1)); [ $tries -ge 2 ] && return 1; fi; done; }
card() { # 空：对照；esc：按 Esc
  quiet 60; echo "== 卡片，${1:-对照不按 Esc} $(date +%T)"; hold; start capture; r=2; rm -f sink.log
  for i in $(seq 1 900); do grep -q "^全屏截图" "$D/log" && break; kill -0 $p 2>/dev/null || break; sleep .1; done
  if [ "$(idle)" -lt 15 ]; then kill $p; fin 5 capture; free drop; return 3; fi
  ./hit "$W/sink.log" $1 & h=$!; open -W -n Sink.app --args $p "$W/sink.log"; wait $h; cat sink.log
  if [ -z "$1" ]; then grep -q "^到时：卡片还在，收到 Esc：0" sink.log && r=0; else grep -q "^通过" sink.log && r=0; grep -q "^到时" sink.log && r=1; fi
  grep -q "^失败" sink.log && r=1; fin 20 capture; free; grep "^制作 GIF：" capture.log; grep -q "^制作 GIF：录完直接转好 true，卡片 true" capture.log || { [ $r = 0 ] && r=1; }; return $r; }
group "Esc 关闭" keys 90 "^失败 0 项" || { echo 没过，不安装; exit 1; }
group "截图录屏 GIF" screens 120 "[1-9] 块屏幕，失败 0 项" || { echo 没过，不安装; exit 1; }
for mode in "" esc; do [ -f "$K/card$mode" ] && continue; t=0; while :; do card $mode; r=$?; [ $r = 0 ] && { touch "$K/card$mode"; echo 符合预期; break; }; [ $r = 3 ] && continue; t=$((t+1)); { [ $r = 1 ] || [ $t -ge 4 ]; } && { echo "没过（$r），不安装"; exit 1; }; done; done
echo "== 新手指引 $(date +%T)"; quiet 20; D=$(mktemp -d "$W/d.XXXX"); PROTOOL_DATA_DIR=$D "$B" > "$D/log" 2>&1 & p=$!; sleep 4
D=$(ls -dt "$W"/d.* | head -1); id=$(./win $p | head -1); [ -n "$id" ] && screencapture -x -o -l$id guide.png; kill -0 $p 2>/dev/null; up=$?; kill $p; wait $p 2>/dev/null; rm -rf "$D"
[ $up = 0 ] && [ -n "$id" ] || { echo "指引没打开，不安装"; exit 1; }
echo "== 安装 $(date +%T)"; [ -e $NEW ] && { echo "已有 $NEW，没装"; exit 1; }; until ! ./win | grep -qE "顺手|Deft"; do sleep 3; done
before=$(ls -t $REP | grep '^pro-tool' | head -1); T=/Applications/.new-deft.app; ditto "$N" $T && codesign --verify --deep --strict $T || { rm -rf $T; exit 1; }
run() { ps -axo pid=,comm= | awk -v c="$1/Contents/MacOS/pro-tool" '{p=$1; sub(/^ *[0-9]+ /,""); if ($0==c) print p}'; }
for pid in $(run $OLD); do kill $pid; done; for i in $(seq 1 20); do [ -z "$(run $OLD)" ] && break; sleep .5; done; [ -n "$(run $OLD)" ] && { rm -rf $T; echo 旧版没退出; exit 1; }
BK=$P/target/replaced/$(date +%m%d-%H%M%S); mkdir -p "$BK"; mv $OLD "$BK/" && mv $T $NEW || { echo 移动失败; exit 1; }
open $NEW; sleep 6; [ -n "$(run $NEW)" ] || { echo 新版没起来，换回; mv $NEW "$BK/"; mv "$BK/顺手.app" $OLD; open $OLD; exit 1; }
echo "已安装 $(defaults read $NEW/Contents/Info CFBundleShortVersionString)，旧版在 $BK"; [ "$before" = "$(ls -t $REP | grep '^pro-tool' | head -1)" ] && echo 没有新的崩溃报告
sqlite3 -readonly "/Library/Application Support/com.apple.TCC/TCC.db" "select service,auth_value from access where client='com.protool.launcher'"
echo "等用户输最后一次钥匙串密码"; for i in $(seq 1 7200); do [ -f "$DATA/history.key" ] && break; sleep 2; done
[ -f "$DATA/history.key" ] || { echo 还没生成 history.key; exit 4; }; echo "history.key 已生成，旧记录已打开 $(date +%T)"; stat -f '%Sp %z 字节' "$DATA/history.key"
