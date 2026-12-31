#import <ApplicationServices/ApplicationServices.h>
#include <string.h>
#include <unistd.h>
// hit <日志> [esc]：测试小窗口说拿到键盘才按 F19 试探（没回音就重发），说收到了才按 Esc，其余情况什么都不按
static int has(const char *f, const char *w) { char b[4096] = {0}; FILE *h = fopen(f, "r"); if (!h) return 0; fread(b, 1, 4095, h); fclose(h); return strstr(b, w) != 0; }
static void key(int k) { CGEventSourceRef s = CGEventSourceCreate(kCGEventSourceStateHIDSystemState); for (int d = 1; d >= 0; d--) { CGEventRef e = CGEventCreateKeyboardEvent(s, k, d); CGEventPost(kCGHIDEventTap, e); CFRelease(e); } CFRelease(s); }
int main(int c, char **v) { if (!CGPreflightPostEventAccess()) { printf("没有发送按键的权限\n"); return 3; }
  for (int i = 0; i < 300 && !has(v[1], "拿到键盘"); i++) usleep(50000); if (!has(v[1], "拿到键盘")) { printf("15 秒没等到小窗口\n"); return 2; }
  for (int i = 0; i < 50 && !has(v[1], "送到了"); i++) { if (i % 6 == 0) key(80); usleep(50000); } if (!has(v[1], "送到了")) { printf("F19 没有回音，不按 Esc\n"); return 2; }
  if (c > 2) { key(53); printf("已按 Esc\n"); } return 0; }
