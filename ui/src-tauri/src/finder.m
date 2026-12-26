#import <AppKit/AppKit.h>

typedef void (*FolderReceiver)(const char *);
@interface AtlasFolderService : NSObject
@property(nonatomic, assign) FolderReceiver receiver;
@end

@implementation AtlasFolderService
- (void)searchFolder:(NSPasteboard *)board userData:(NSString *)data error:(NSString **)error {
    NSArray<NSURL *> *urls = [board readObjectsForClasses:@[NSURL.class]
        options:@{NSPasteboardURLReadingFileURLsOnlyKey: @YES}];
    NSNumber *directory = nil;
    if (urls.count != 1 || ![urls.firstObject getResourceValue:&directory
            forKey:NSURLIsDirectoryKey error:nil] || !directory.boolValue) {
        if (error) *error = @"Выберите одну папку в Finder.";
        return;
    }
    const char *path = urls.firstObject.fileSystemRepresentation;
    if (path && self.receiver) self.receiver(path);
}
@end

void atlas_install_folder_service(FolderReceiver receiver) {
    static AtlasFolderService *service;
    service = [AtlasFolderService new];
    service.receiver = receiver;
    NSApp.servicesProvider = service;
}
