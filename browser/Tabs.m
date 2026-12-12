// Only explicit snapshots of personal web tabs go to disk. Recently
// closed URLs live in this App alone and expire with the Terminal.
#import "Page.h"

static NSMutableDictionary<NSNumber *, NSMutableArray *> *closed;

BOOL hasClosedTab(unsigned anchor) { return closed[@(anchor)].count != 0; }
void forgetTabs(unsigned anchor) { [closed removeObjectForKey:@(anchor)]; }
static BOOL eligible(NSString *address) { return address.length <= 8192 && webURL(address); }
void rememberTab(Page *page) {
  if (page.owner || page.forgotten || !eligible(page.address))
    return;
  if (!closed)
    closed = [NSMutableDictionary dictionary];
  NSNumber *key = @(page.anchor);
  if (!closed[key])
    closed[key] = [NSMutableArray array];
  NSMutableArray *stack = closed[key];
  if (stack.count >= 10)
    [stack removeObjectAtIndex:0];
  [stack addObject:page.address];
}

static NSString *folder(void) {
  NSDictionary *env = NSProcessInfo.processInfo.environment;
  return browserTesting()
             ? env[@"MOONSHIP_RUNTIME_DIR"]
             : [env[@"HOME"] stringByAppendingPathComponent:
                                 @"Library/Application Support/com.bgnresearch.moonship"];
}
static NSString *file(void) {
  return [folder() stringByAppendingPathComponent:@"PersonalTabs.json"];
}
static void save(Page *p, NSDictionary *snapshot) {
  NSFileManager *fm = NSFileManager.defaultManager;
  NSString *tmp = [folder() stringByAppendingPathComponent:NSUUID.UUID.UUIDString];
  if (![fm createDirectoryAtPath:folder()
          withIntermediateDirectories:YES
                           attributes:@{
                             NSFilePosixPermissions : @0700
                           }
                                error:nil] ||
      ![fm createFileAtPath:tmp
                   contents:jsonData(snapshot)
                 attributes:@{
                   NSFilePosixPermissions : @0600
                 }] ||
      rename(tmp.fileSystemRepresentation, file().fileSystemRepresentation)) {
    [fm removeItemAtPath:tmp error:nil];
    browserNotice(p, @"Could not save personal tabs");
  }
}
void manageTabs(unsigned anchor, Page *p, NSString *op, NSArray<Page *> *tabs) {
  if ([op isEqual:@"reopen"]) {
    NSMutableArray *stack = closed[@(anchor)];
    Page *restored = stack.lastObject ? openPersonal(anchor, stack.lastObject) : nil;
    if (restored) {
      [stack removeLastObject];
      [restored activate:YES];
    } else
      browserNotice(p, @"No recently closed personal tabs in this Terminal");
    return;
  }
  if ([op isEqual:@"forget-tabs"]) {
    if (![NSFileManager.defaultManager removeItemAtPath:file() error:nil])
      browserNotice(p, @"No saved tabs to remove");
    return;
  }
  if ([op isEqual:@"save-tabs"]) {
    NSMutableArray *addresses = [NSMutableArray array];
    NSUInteger selected = 0;
    for (Page *tab in tabs)
      if (!tab.owner && eligible(tab.address)) {
        if (tab == p)
          selected = addresses.count;
        [addresses addObject:tab.address];
      }
    NSDictionary *snapshot = @{@"tabs" : addresses, @"active" : @(selected)};
    if (!addresses.count || addresses.count > 24) {
      browserNotice(p, @"Open between 1 and 24 personal web tabs to save a group");
      return;
    }
    if (browserTesting()) {
      save(p, snapshot);
      return;
    }
    NSAlert *a = [NSAlert new];
    a.messageText =
        [NSString stringWithFormat:@"Save personal tabs on this Mac (%lu)?", addresses.count];
    a.informativeText = @"This replaces the saved group. Full URLs may include private links and "
                        @"tokens. Agent tabs and addresses with embedded passwords are skipped. "
                        @"Restore from Browser Actions after reopening Moonship.";
    [a addButtonWithTitle:@"Save Tabs"];
    [a addButtonWithTitle:@"Cancel"];
    [a beginSheetModalForWindow:p.nativeWindow
              completionHandler:^(NSModalResponse response) {
                if (response == NSAlertFirstButtonReturn)
                  save(p, snapshot);
              }];
    return;
  }
  if ([op isEqual:@"restore-tabs"]) {
    NSDictionary *attrs = [NSFileManager.defaultManager attributesOfItemAtPath:file() error:nil];
    NSData *data = attrs.fileSize <= 2 * 1024 * 1024 && [attrs.fileType isEqual:NSFileTypeRegular]
                       ? [NSData dataWithContentsOfFile:file()]
                       : nil;
    NSDictionary *snapshot =
        data ? [NSJSONSerialization JSONObjectWithData:data options:0 error:nil] : nil;
    NSArray *entries = [snapshot isKindOfClass:NSDictionary.class] ? snapshot[@"tabs"] : nil;
    if (![entries isKindOfClass:NSArray.class] || !entries.count || entries.count > 24) {
      browserNotice(p, @"No saved personal tabs to restore");
      return;
    }
    NSUInteger selected = [snapshot[@"active"] isKindOfClass:NSNumber.class]
                              ? [snapshot[@"active"] unsignedIntegerValue]
                              : 0;
    Page *active = nil;
    NSMutableArray *available = [tabs mutableCopy];
    for (NSUInteger i = 0; i < entries.count; i++) {
      id address = entries[i];
      if (![address isKindOfClass:NSString.class] || !eligible(address))
        continue;
      Page *existing = nil;
      for (Page *tab in available)
        if (!tab.owner && [tab.address isEqual:address]) {
          existing = tab;
          break;
        }
      Page *opened = existing ?: openPersonal(anchor, address);
      if (!opened) {
        browserNotice(p, @"Could not restore all personal tabs");
        break;
      }
      if (existing)
        [available removeObject:existing];
      if (!active || i == selected)
        active = opened;
    }
    [active activate:YES];
  }
}
