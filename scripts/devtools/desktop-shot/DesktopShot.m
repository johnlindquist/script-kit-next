// macOS 14.2+: no display/window enumeration. Only a filter from Apple's
// visible sharing picker may supply the single image. No input or audio.
#import <AppKit/AppKit.h>
#import <ScreenCaptureKit/ScreenCaptureKit.h>
#import <sys/stat.h>
#import <math.h>

static BOOL blocked(void) {
    NSDictionary<NSString *, NSString *> *env = NSProcessInfo.processInfo.environment;
    return (env[@"CI"].length && ![env[@"CI"] isEqual:@"false"] && ![env[@"CI"] isEqual:@"0"]) ||
        (env[@"SCRIPT_KIT_NONINTERACTIVE"].length && ![env[@"SCRIPT_KIT_NONINTERACTIVE"] isEqual:@"0"]) ||
        [env[@"SCRIPT_KIT_ALLOW_SCREEN_CAPTURE"] isEqual:@"0"];
}
@interface Shot : NSObject <NSApplicationDelegate,SCContentSharingPickerObserver>
@property(nonatomic,copy) NSString *requestID;
@property(nonatomic,strong) NSURL *directory;
@property(nonatomic) BOOL claimed, finished;
@end
@implementation Shot
- (BOOL)record:(NSString *)status extra:(NSDictionary *)extra {
    NSMutableDictionary *record=[@{@"schemaVersion":@1,@"id":self.requestID,@"status":status} mutableCopy];
    [record addEntriesFromDictionary:extra];
    NSData *data=[NSJSONSerialization dataWithJSONObject:record options:0 error:nil];
    return data && [data writeToURL:[self.directory URLByAppendingPathComponent:@"receipt.json"] options:NSDataWritingAtomic error:nil];
}
- (void)finish:(NSString *)status extra:(NSDictionary *)extra {
    if(self.finished)return; self.finished=YES;
    BOOL saved=[self record:status extra:extra];
    if(!saved)fprintf(stderr,"receipt unavailable\n");
    SCContentSharingPicker *picker=SCContentSharingPicker.sharedPicker;
    [picker removeObserver:self]; picker.active=NO;
    [NSApp terminate:nil];
}
- (void)applicationDidFinishLaunching:(NSNotification *)notification {
    NSFileManager *fm=NSFileManager.defaultManager;
    NSURL *support=[fm URLsForDirectory:NSApplicationSupportDirectory inDomains:NSUserDomainMask].firstObject;
    NSURL *root=[support URLByAppendingPathComponent:@"Script Kit Desktop Shots" isDirectory:YES];
    if(![fm createDirectoryAtURL:root withIntermediateDirectories:YES attributes:@{NSFilePosixPermissions:@0700} error:nil]){[NSApp terminate:nil];return;}
    struct stat st;
    if(lstat(root.fileSystemRepresentation,&st)||!S_ISDIR(st.st_mode)||st.st_uid!=getuid()||(st.st_mode&0077)){[NSApp terminate:nil];return;}
    self.directory=[root URLByAppendingPathComponent:self.requestID isDirectory:YES];
    if(mkdir(self.directory.fileSystemRepresentation,0700)!=0 || ![self record:@"awaiting_selection" extra:@{}]){[NSApp terminate:nil];return;}
    SCContentSharingPicker *picker=SCContentSharingPicker.sharedPicker;
    SCContentSharingPickerConfiguration *config=[SCContentSharingPickerConfiguration new];
    config.allowedPickerModes=SCContentSharingPickerModeSingleDisplay;
    picker.defaultConfiguration=config;[picker addObserver:self];picker.active=YES;
    [picker presentPickerUsingContentStyle:SCShareableContentStyleDisplay];
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW,300*NSEC_PER_SEC),dispatch_get_main_queue(),^{[self finish:@"expired" extra:@{}];});
}
- (void)contentSharingPicker:(SCContentSharingPicker *)p didCancelForStream:(SCStream *)stream {
    dispatch_async(dispatch_get_main_queue(),^{if(!self.claimed)[self finish:@"cancelled" extra:@{}];});
}
- (void)contentSharingPickerStartDidFailWithError:(NSError *)err {
    dispatch_async(dispatch_get_main_queue(),^{[self finish:@"picker_unavailable" extra:@{@"domain":err.domain,@"code":@(err.code)}];});
}
- (void)contentSharingPicker:(SCContentSharingPicker *)picker didUpdateWithFilter:(SCContentFilter *)filter forStream:(SCStream *)stream {
    dispatch_async(dispatch_get_main_queue(),^{
        if(self.claimed||self.finished)return;self.claimed=YES;
        if(stream || filter.style!=SCShareableContentStyleDisplay){[self finish:@"unexpected_selection" extra:@{}];return;}
        CGSize size=filter.contentRect.size; double scale=filter.pointPixelScale;
        if(!isfinite(size.width)||!isfinite(size.height)||!isfinite(scale)||size.width<=0||size.height<=0||scale<=0){[self finish:@"invalid_dimensions" extra:@{}];return;}
        scale=MIN(scale,2048.0/MAX(size.width,size.height));
        SCStreamConfiguration *cfg=[SCStreamConfiguration new];cfg.width=MAX(1,lround(size.width*scale));cfg.height=MAX(1,lround(size.height*scale));cfg.showsCursor=NO;cfg.capturesAudio=NO;
        [SCScreenshotManager captureImageWithFilter:filter configuration:cfg completionHandler:^(CGImageRef img,NSError *err){
            if(img)CGImageRetain(img);
            dispatch_async(dispatch_get_main_queue(),^{
                if(self.finished){if(img)CGImageRelease(img);return;}
                if(err||!img){if(img)CGImageRelease(img);[self finish:@"capture_failed" extra:@{@"domain":err.domain?:@"noImage",@"code":@(err.code)}];return;}
                size_t w=CGImageGetWidth(img),h=CGImageGetHeight(img);NSData *png=nil;
                if(w>0&&h>0&&w<=2048&&h<=2048)png=[[[NSBitmapImageRep alloc]initWithCGImage:img] representationUsingType:NSBitmapImageFileTypePNG properties:@{}];CGImageRelease(img);
                NSURL *file=[self.directory URLByAppendingPathComponent:@"desktop.png"];
                if(!png.length||![png writeToURL:file options:NSDataWritingWithoutOverwriting error:nil]){[self finish:@"save_failed" extra:@{}];return;}
                [self finish:@"captured" extra:@{@"file":@"desktop.png",@"width":@(w),@"height":@(h),@"bytes":@(png.length)}];
            });
        }];
    });
}
@end
int main(int argc,const char **argv){@autoreleasepool{
    if(blocked()){fprintf(stderr,"NONINTERACTIVE_SAFETY_REFUSED\n");return 2;}
    NSUUID *rid=NSUUID.UUID;
    if(argc==3 && !strcmp(argv[1],"--request")){rid=[[NSUUID alloc]initWithUUIDString:@(argv[2])];if(!rid)return 2;}
    else if(argc!=1 && !(argc==2&&!strncmp(argv[1],"-psn_",5)))return 2;
    umask(0077); Shot *shot=[Shot new];shot.requestID=rid.UUIDString.lowercaseString;
    [NSApplication sharedApplication];[NSApp setActivationPolicy:NSApplicationActivationPolicyAccessory];NSApp.delegate=shot;[NSApp run];(void)shot.finished;
    return 0;
}}
