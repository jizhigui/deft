#import <Cocoa/Cocoa.h>
// win：列出屏幕上的大浮层（应用名 宽 高）；win <pid>：这个进程 800 宽的面板的窗口编号
int main(int c, char **v) { @autoreleasepool { for (NSDictionary *w in CFBridgingRelease(CGWindowListCopyWindowInfo(kCGWindowListOptionOnScreenOnly, 0))) { NSDictionary *b = w[@"kCGWindowBounds"]; int x = [b[@"Width"] intValue], y = [b[@"Height"] intValue];
  if (c > 1) { if ([w[@"kCGWindowOwnerPID"] intValue] == atoi(v[1]) && x == 800) printf("%d\n", [w[@"kCGWindowNumber"] intValue]); }
  else if ([w[@"kCGWindowLayer"] intValue] > 0 && x > 300 && y > 150) printf("%s %d %d\n", [w[@"kCGWindowOwnerName"] UTF8String], x, y); } } }
