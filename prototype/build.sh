#!/bin/zsh
# 用法：./build.sh 编译；./build.sh check 编译并自检；./build.sh run 编译并启动
# 直接用 swiftc，不依赖 Xcode。
set -e
cd "${0:A:h}"
mkdir -p build
flags=(-O -wmo -swift-version 5 -target "$(uname -m)-apple-macosx14.0"
       -sdk "$(xcrun --show-sdk-path)" -module-cache-path "$PWD/build/cache")

# 部分 Command Line Tools 升级后残留旧的 module.modulemap，与 bridging.modulemap
# 重复定义 SwiftBridging。编译时用 overlay 屏蔽旧文件，不改系统目录。
inc=/Library/Developer/CommandLineTools/usr/include/swift
if [[ -f $inc/module.modulemap && -f $inc/bridging.modulemap ]]; then
  : > build/empty.modulemap
  print -r -- '{"version":0,"case-sensitive":"false","roots":[{"type":"directory","name":"'$inc'","contents":[{"type":"file","name":"module.modulemap","external-contents":"'$PWD'/build/empty.modulemap"}]}]}' > build/vfs.yaml
  flags+=(-vfsoverlay "$PWD/build/vfs.yaml" -Xcc -ivfsoverlay -Xcc "$PWD/build/vfs.yaml")
fi

swiftc $flags -parse-as-library -emit-library -static -emit-module -module-name LauncherCore \
  Sources/LauncherCore/*.swift -emit-module-path build/LauncherCore.swiftmodule -o build/libLauncherCore.a
swiftc $flags -I build -L build -lLauncherCore Sources/corecheck/main.swift -o build/corecheck & a=$!
swiftc $flags -I build -L build -lLauncherCore Sources/Launcher/main.swift -o build/Launcher & b=$!
wait $a; wait $b
case "$1" in
  check) build/corecheck ;;
  run) exec build/Launcher ;;
esac
