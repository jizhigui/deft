#!/bin/zsh
# 在 Mac 上同时构建两个安装包，输出到 installers/
# 依赖：Rust（含 x86_64-apple-darwin、x86_64-pc-windows-gnu 两个目标）、brew install mingw-w64 makensis
set -e
cd "${0:A:h}/.."
export PATH=$HOME/.cargo/bin:$PATH CI=true # CI=true：打包 dmg 时不操控访达
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc
# 有自签名证书就用它：身份固定，更新后辅助功能、录屏授权不会失效。没有时退回临时签名（tauri.conf.json 里的 "-"）
cert="ProTool Self-Signed"
if security find-identity -p codesigning | grep -q "\"$cert\""; then
  export APPLE_SIGNING_IDENTITY=$cert
else
  echo "警告：钥匙串里没有证书 $cert，本次用临时签名，更新后需要重新授权" >&2
fi
npm run build
skip='{"build":{"beforeBuildCommand":""}}' # 界面已构建一次，避免两边同时写 dist/
npx tauri build --config $skip --target universal-apple-darwin --bundles app,dmg & mac=$!
CARGO_TARGET_DIR=$PWD/target/win npx tauri build --config $skip --target x86_64-pc-windows-gnu --bundles nsis & win=$!
wait $mac; wait $win
mkdir -p installers
rm -f installers/ProTool_*(N) installers/顺手_*(N) installers/Deft_*(N) # 避免留下旧包
version=$(node -p 'require("./src-tauri/tauri.conf.json").version')
cp target/universal-apple-darwin/release/bundle/dmg/Deft_${version}_universal.dmg \
  target/win/x86_64-pc-windows-gnu/release/bundle/nsis/Deft_${version}_x64-setup.exe installers/
ls -l installers
