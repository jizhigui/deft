#import <AppKit/AppKit.h>
#include <signal.h>
// sink <pid> <日志>：开个小窗口接按键，看 pid 的完成卡片是否收起、Esc 是否照样送到这里
static NSUInteger cards(int pid) { NSUInteger n = 0; for (NSDictionary *w in CFBridgingRelease(CGWindowListCopyWindowInfo(kCGWindowListOptionOnScreenOnly, 0))) { int layer = [w[@"kCGWindowLayer"] intValue]; if ([w[@"kCGWindowOwnerPID"] intValue] != pid || layer <= 0 || layer == 25) continue;
    if ([w[@"kCGWindowBounds"][@"Width"] intValue] != 64) n++; } return n; } // 64×64 是自测的贴图
static FILE *out; static double t0;
static double now(void) { return NSProcessInfo.processInfo.systemUptime - t0; }
static void say(NSString *s) { fprintf(out, "%s（%.1f 秒）\n", s.UTF8String, now()); fflush(out); }
static void until(double limit, BOOL (^ok)(void), void (^then)(void), void (^fail)(void)) { if (ok()) then(); else if (now() > limit) fail(); else dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 50000000), dispatch_get_main_queue(), ^{ until(limit, ok, then, fail); }); }
int main(int c, char **v) { @autoreleasepool { int pid = atoi(v[1]); out = fopen(v[2], "w"); t0 = NSProcessInfo.processInfo.systemUptime; __block BOOL got = NO, probe = NO;
  NSApplication *app = NSApplication.sharedApplication; [app setActivationPolicy:NSApplicationActivationPolicyRegular];
  NSWindow *w = [[NSWindow alloc] initWithContentRect:NSMakeRect(300, 300, 220, 80) styleMask:NSWindowStyleMaskTitled backing:NSBackingStoreBuffered defer:NO]; w.title = @"测试中，马上关闭"; w.level = NSFloatingWindowLevel;
  [NSEvent addLocalMonitorForEventsMatchingMask:NSEventMaskKeyDown handler:^NSEvent *(NSEvent *e) { if (e.keyCode == 53) got = YES; if (e.keyCode == 80) probe = YES; return nil; }];
  dispatch_async(dispatch_get_main_queue(), ^{ [w makeKeyAndOrderFront:nil]; [app activateIgnoringOtherApps:YES];
    until(1.5, ^BOOL { return w.isKeyWindow && app.isActive && cards(pid); }, ^{ say(@"拿到键盘，卡片在");
      until(3.0, ^BOOL { return probe; }, ^{ if (!cards(pid)) { say(@"失败 试探键后卡片就没了"); exit(1); } say(@"试探键送到了");
        until(4.5, ^BOOL { return got && !cards(pid); }, ^{ if (kill(pid, 0)) { say(@"无效 测试程序已退出"); exit(2); } say(@"通过 按 Esc 后卡片收起，当前应用也收到 Esc"); exit(0); },
          ^{ if (kill(pid, 0)) { say(@"无效 测试程序已退出"); exit(2); } say([NSString stringWithFormat:@"到时：卡片%@，收到 Esc：%d", cards(pid) ? @"还在" : @"没了", got]); exit(1); }); },
        ^{ say(@"工具：试探键没送到"); exit(2); }); },
      ^{ say([NSString stringWithFormat:@"工具：键盘 %d，前台 %d，卡片 %lu", w.isKeyWindow, app.isActive, cards(pid)]); exit(2); }); });
  [app run]; } }
