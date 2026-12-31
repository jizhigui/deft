#import <AppKit/AppKit.h>
// 只在内存里留住剪贴板，标准输入关闭后放回
int main() { @autoreleasepool { NSPasteboard *p = NSPasteboard.generalPasteboard; NSMutableArray *kept = [NSMutableArray array];
  for (NSPasteboardItem *i in p.pasteboardItems) { NSPasteboardItem *n = [NSPasteboardItem new]; for (NSString *t in i.types) { NSData *d = [i dataForType:t]; if (d) [n setData:d forType:t]; } [kept addObject:n]; }
  getchar(); if (kept.count) { [p clearContents]; [p writeObjects:kept]; } } }
