#import <AppKit/AppKit.h>
#import <ApplicationServices/ApplicationServices.h>
#import <AVFoundation/AVFoundation.h>
#import <Carbon/Carbon.h>
#import <ServiceManagement/ServiceManagement.h>

typedef void (*AudioCallback)(void *, const uint8_t *, size_t);
typedef void (*ShortcutCallback)(void *, bool);

static void set_error(char **output, NSString *message) {
    *output = strdup(message.UTF8String);
}

void soletrando_free_string(char *string) {
    free(string);
}

static NSArray<AVCaptureDevice *> *microphones(void) {
    if (@available(macOS 14.0, *)) {
        return [AVCaptureDeviceDiscoverySession
            discoverySessionWithDeviceTypes:@[AVCaptureDeviceTypeMicrophone, AVCaptureDeviceTypeExternal]
            mediaType:AVMediaTypeAudio position:AVCaptureDevicePositionUnspecified].devices;
    }
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
    return [AVCaptureDevice devicesWithMediaType:AVMediaTypeAudio];
#pragma clang diagnostic pop
}

char *soletrando_microphones(void) {
    @autoreleasepool {
        NSMutableArray *devices = [NSMutableArray array];
        for (AVCaptureDevice *device in microphones()) {
            [devices addObject:@{ @"id": device.uniqueID, @"label": device.localizedName }];
        }
        NSData *json = [NSJSONSerialization dataWithJSONObject:devices options:0 error:NULL];
        NSString *encoded = [[NSString alloc] initWithData:json encoding:NSUTF8StringEncoding];
        return encoded ? strdup(encoded.UTF8String) : NULL;
    }
}

@interface SoletrandoCapture : NSObject <AVCaptureAudioDataOutputSampleBufferDelegate> {
@public
    AVCaptureSession *session;
    AVCaptureAudioDataOutput *output;
    dispatch_queue_t delivery;
    dispatch_queue_t control;
    AudioCallback callback;
    void *context;
}
@end

@implementation SoletrandoCapture
- (void)captureOutput:(AVCaptureOutput *)source
    didOutputSampleBuffer:(CMSampleBufferRef)sample fromConnection:(AVCaptureConnection *)connection {
    (void)source;
    (void)connection;
    const AudioStreamBasicDescription *format = CMAudioFormatDescriptionGetStreamBasicDescription(
        CMSampleBufferGetFormatDescription(sample));
    if (!format || format->mFormatID != kAudioFormatLinearPCM || format->mSampleRate != 16000 ||
        format->mChannelsPerFrame != 1 || format->mBitsPerChannel != 16 ||
        !(format->mFormatFlags & kAudioFormatFlagIsSignedInteger) ||
        (format->mFormatFlags & kAudioFormatFlagIsBigEndian)) {
        return;
    }
    CMBlockBufferRef buffer = CMSampleBufferGetDataBuffer(sample);
    if (!buffer) {
        return;
    }
    size_t length = CMBlockBufferGetDataLength(buffer);
    char *bytes = NULL;
    if (CMBlockBufferIsRangeContiguous(buffer, 0, length) &&
        CMBlockBufferGetDataPointer(buffer, 0, NULL, NULL, &bytes) == kCMBlockBufferNoErr) {
        callback(context, (const uint8_t *)bytes, length);
    } else {
        NSMutableData *copy = [NSMutableData dataWithLength:length];
        if (CMBlockBufferCopyDataBytes(buffer, 0, length, copy.mutableBytes) == kCMBlockBufferNoErr) {
            callback(context, copy.bytes, length);
        }
    }
}
@end

void *soletrando_capture_start(const char *device_id, AudioCallback callback, void *context, char **error) {
    AVAuthorizationStatus status = [AVCaptureDevice authorizationStatusForMediaType:AVMediaTypeAudio];
    if (status == AVAuthorizationStatusNotDetermined) {
        [AVCaptureDevice requestAccessForMediaType:AVMediaTypeAudio completionHandler:^(BOOL granted) {
            (void)granted;
        }];
        set_error(error, @"Allow microphone access, then start recording again.");
        return NULL;
    }
    if (status != AVAuthorizationStatusAuthorized) {
        set_error(error, @"Allow Soletrando in System Settings → Privacy & Security → Microphone.");
        return NULL;
    }

    AVCaptureDevice *device = device_id
        ? [AVCaptureDevice deviceWithUniqueID:[NSString stringWithUTF8String:device_id]]
        : [AVCaptureDevice defaultDeviceWithMediaType:AVMediaTypeAudio];
    if (!device) {
        set_error(error, @"The selected microphone is disconnected. Choose another microphone.");
        return NULL;
    }
    NSError *input_error = nil;
    AVCaptureDeviceInput *input = [AVCaptureDeviceInput deviceInputWithDevice:device error:&input_error];
    if (!input) {
        set_error(error, input_error.localizedDescription ?: @"Cannot open the microphone.");
        return NULL;
    }

    SoletrandoCapture *capture = [[SoletrandoCapture alloc] init];
    capture->session = [[AVCaptureSession alloc] init];
    capture->output = [[AVCaptureAudioDataOutput alloc] init];
    capture->output.audioSettings = @{
        AVFormatIDKey: @(kAudioFormatLinearPCM),
        AVSampleRateKey: @16000,
        AVNumberOfChannelsKey: @1,
        AVLinearPCMBitDepthKey: @16,
        AVLinearPCMIsFloatKey: @NO,
        AVLinearPCMIsBigEndianKey: @NO,
        AVLinearPCMIsNonInterleaved: @NO,
    };
    if (![capture->session canAddInput:input]) {
        set_error(error, @"Cannot connect the microphone to the capture session.");
        return NULL;
    }
    [capture->session addInput:input];
    if (![capture->session canAddOutput:capture->output]) {
        set_error(error, @"Cannot configure microphone audio output.");
        return NULL;
    }
    [capture->session addOutput:capture->output];
    capture->delivery = dispatch_queue_create("dev.soletrando.audio.delivery", DISPATCH_QUEUE_SERIAL);
    capture->control = dispatch_queue_create("dev.soletrando.audio.control", DISPATCH_QUEUE_SERIAL);
    capture->callback = callback;
    capture->context = context;
    [capture->output setSampleBufferDelegate:capture queue:capture->delivery];
    dispatch_async(capture->control, ^{ [capture->session startRunning]; });
    return (__bridge_retained void *)capture;
}

void soletrando_capture_stop(void *handle) {
    @autoreleasepool {
        SoletrandoCapture *capture = (__bridge_transfer SoletrandoCapture *)handle;
        dispatch_sync(capture->control, ^{
            [capture->session stopRunning];
            [capture->output setSampleBufferDelegate:nil queue:NULL];
        });
        // Wait for all callbacks before Rust releases their context.
        dispatch_sync(capture->delivery, ^{});
    }
}

bool soletrando_accessibility(bool prompt) {
    if (!prompt) {
        return AXIsProcessTrusted();
    }
    NSDictionary *options = @{(__bridge NSString *)kAXTrustedCheckOptionPrompt: @YES};
    return AXIsProcessTrustedWithOptions((__bridge CFDictionaryRef)options);
}

bool soletrando_type_unicode(const uint16_t *text, size_t length) {
    CGEventRef down = CGEventCreateKeyboardEvent(NULL, 0, true);
    CGEventRef up = CGEventCreateKeyboardEvent(NULL, 0, false);
    bool success = down && up;
    if (success) {
        CGEventSetFlags(down, 0);
        CGEventSetFlags(up, 0);
        CGEventKeyboardSetUnicodeString(down, length, text);
        CGEventKeyboardSetUnicodeString(up, length, text);
        CGEventPost(kCGHIDEventTap, down);
        CGEventPost(kCGHIDEventTap, up);
    }
    if (down) CFRelease(down);
    if (up) CFRelease(up);
    return success;
}

bool soletrando_starts_at_login(void) {
    return SMAppService.mainAppService.status == SMAppServiceStatusEnabled;
}

bool soletrando_set_login(bool enabled, char **message) {
    SMAppService *service = SMAppService.mainAppService;
    SMAppServiceStatus status = service.status;
    if ((!enabled && status == SMAppServiceStatusNotRegistered) ||
        (enabled && status == SMAppServiceStatusEnabled)) {
        return true;
    }
    NSError *error = nil;
    if (enabled && status != SMAppServiceStatusRequiresApproval) {
        [service registerAndReturnError:&error];
        status = service.status;
    } else if (!enabled) {
        if ([service unregisterAndReturnError:&error]) {
            return true;
        }
        set_error(message, error.localizedDescription ?: @"Cannot remove the Soletrando login item.");
        return false;
    }
    if (status == SMAppServiceStatusRequiresApproval) {
        [SMAppService openSystemSettingsLoginItems];
        set_error(message, @"Allow Soletrando in System Settings → Login Items, then try again.");
        return false;
    }
    if (status == SMAppServiceStatusEnabled) {
        return true;
    }
    set_error(message, error.localizedDescription ?: @"Cannot register Soletrando as a login item.");
    return false;
}

typedef struct {
    UInt32 key;
    UInt32 modifiers;
    const char *label;
} Shortcut;

static const Shortcut shortcuts[] = {
    {kVK_Space, controlKey | shiftKey, "Ctrl + Shift + Space"},
    {kVK_Space, controlKey | optionKey, "Ctrl + Option + Space"},
    {kVK_Space, cmdKey | shiftKey, "Command + Shift + Space"},
    {kVK_ANSI_D, controlKey | optionKey, "Ctrl + Option + D"},
    {kVK_F8, 0, "F8"},
};
static NSString *const shortcut_preference = @"DictationShortcut";

typedef struct {
    EventHandlerRef handler;
    EventHotKeyRef hotkey;
    UInt32 id;
    NSInteger index;
    bool down;
    ShortcutCallback callback;
    void *context;
} ShortcutRegistration;

static OSStatus shortcut_event(EventHandlerCallRef handler, EventRef event, void *context) {
    (void)handler;
    ShortcutRegistration *registration = context;
    EventHotKeyID id;
    OSStatus status = GetEventParameter(event, kEventParamDirectObject, typeEventHotKeyID,
        NULL, sizeof(id), NULL, &id);
    if (status != noErr || id.signature != 0x536f6c74 || id.id != registration->id) {
        return eventNotHandledErr;
    }
    bool down = GetEventKind(event) == kEventHotKeyPressed;
    if (down != registration->down) {
        registration->down = down;
        registration->callback(registration->context, down);
    }
    return noErr;
}

static bool bind_shortcut(ShortcutRegistration *registration, NSInteger index) {
    Shortcut shortcut = shortcuts[index];
    EventHotKeyRef hotkey;
    EventHotKeyID id = {0x536f6c74, registration->id + 1};
    if (RegisterEventHotKey(shortcut.key, shortcut.modifiers, id, GetApplicationEventTarget(),
        kEventHotKeyExclusive, &hotkey) != noErr) {
        return false;
    }
    if (registration->hotkey) {
        UnregisterEventHotKey(registration->hotkey);
    }
    registration->id = id.id;
    registration->hotkey = hotkey;
    registration->index = index;
    return true;
}

void *soletrando_shortcut_start(ShortcutCallback callback, void *context, const char **label, char **error) {
    ShortcutRegistration *registration = calloc(1, sizeof(*registration));
    if (!registration) {
        set_error(error, @"Cannot allocate the global shortcut.");
        return NULL;
    }
    registration->callback = callback;
    registration->context = context;
    EventTypeSpec events[] = {
        {kEventClassKeyboard, kEventHotKeyPressed},
        {kEventClassKeyboard, kEventHotKeyReleased},
    };
    OSStatus status = InstallEventHandler(GetApplicationEventTarget(), shortcut_event, 2, events,
        registration, &registration->handler);
    if (status != noErr) {
        free(registration);
        set_error(error, @"Cannot register global shortcut events.");
        return NULL;
    }
    NSInteger saved = [NSUserDefaults.standardUserDefaults integerForKey:shortcut_preference];
    const NSInteger count = sizeof(shortcuts) / sizeof(shortcuts[0]);
    if (saved < 0 || saved >= count) saved = 0;
    if (!bind_shortcut(registration, saved)) {
        for (NSInteger index = 0; index < count && !registration->hotkey; index++) {
            if (index != saved) bind_shortcut(registration, index);
        }
    }
    if (!registration->hotkey) {
        RemoveEventHandler(registration->handler);
        free(registration);
        set_error(error, @"All Soletrando shortcuts are already in use.");
        return NULL;
    }
    *label = shortcuts[registration->index].label;
    return registration;
}

const char *soletrando_shortcut_configure(void *handle, char **error) {
    ShortcutRegistration *registration = handle;
    NSPopUpButton *picker = [[NSPopUpButton alloc] initWithFrame:NSMakeRect(0, 0, 232, 28) pullsDown:NO];
    for (size_t index = 0; index < sizeof(shortcuts) / sizeof(shortcuts[0]); index++) {
        [picker addItemWithTitle:[NSString stringWithUTF8String:shortcuts[index].label]];
    }
    [picker selectItemAtIndex:registration->index];
    NSAlert *alert = [[NSAlert alloc] init];
    alert.messageText = @"Change shortcut";
    alert.informativeText = @"Choose a global shortcut for dictation.";
    alert.accessoryView = picker;
    [alert addButtonWithTitle:@"Save"];
    [alert addButtonWithTitle:@"Cancel"];
    if ([alert runModal] != NSAlertFirstButtonReturn) return NULL;

    NSInteger index = picker.indexOfSelectedItem;
    if (index != registration->index && !bind_shortcut(registration, index)) {
        set_error(error, @"That shortcut is already in use. Choose another shortcut.");
        return NULL;
    }
    if (registration->down) {
        registration->down = false;
        registration->callback(registration->context, false);
    }
    [NSUserDefaults.standardUserDefaults setInteger:index forKey:shortcut_preference];
    return shortcuts[index].label;
}

void soletrando_shortcut_stop(void *handle) {
    ShortcutRegistration *registration = handle;
    UnregisterEventHotKey(registration->hotkey);
    RemoveEventHandler(registration->handler);
    free(registration);
}

typedef void (*TrayCallback)(void *, bool);

@interface SoletrandoTray : NSObject
@property NSStatusItem *item;
@property TrayCallback callback;
@property void *context;
- (void)open:(id)sender;
- (void)quit:(id)sender;
@end

@implementation SoletrandoTray
- (void)open:(id)sender { (void)sender; self.callback(self.context, false); }
- (void)quit:(id)sender { (void)sender; self.callback(self.context, true); }
@end

void soletrando_tray_status(void *handle, uint8_t status) {
    SoletrandoTray *tray = (__bridge SoletrandoTray *)handle;
    tray.item.button.contentTintColor = status == 1 ? NSColor.systemGreenColor
        : status == 2 ? NSColor.systemRedColor : nil;
    tray.item.button.toolTip = status == 1 ? @"Soletrando — Listening"
        : status == 2 ? @"Soletrando — Engine offline" : @"Soletrando";
}

void *soletrando_tray_start(TrayCallback callback, void *context) {
    SoletrandoTray *tray = [[SoletrandoTray alloc] init];
    tray.callback = callback;
    tray.context = context;
    tray.item = [NSStatusBar.systemStatusBar statusItemWithLength:NSVariableStatusItemLength];
    NSImage *image = [NSImage imageWithSystemSymbolName:@"mic" accessibilityDescription:@"Soletrando"];
    image.template = YES;
    tray.item.button.image = image;
    NSMenu *menu = [[NSMenu alloc] initWithTitle:@"Soletrando"];
    [menu addItemWithTitle:@"Open Soletrando" action:@selector(open:) keyEquivalent:@""].target = tray;
    [menu addItem:NSMenuItem.separatorItem];
    [menu addItemWithTitle:@"Quit Soletrando" action:@selector(quit:) keyEquivalent:@"q"].target = tray;
    tray.item.menu = menu;
    void *handle = (__bridge_retained void *)tray;
    soletrando_tray_status(handle, 0);
    return handle;
}

void soletrando_tray_stop(void *handle) {
    SoletrandoTray *tray = (__bridge_transfer SoletrandoTray *)handle;
    [NSStatusBar.systemStatusBar removeStatusItem:tray.item];
}

void soletrando_show_indicator(void *view) {
    NSWindow *window = ((__bridge NSView *)view).window;
    window.hidesOnDeactivate = NO;
    window.ignoresMouseEvents = YES;
    [window orderFrontRegardless];
}

void soletrando_restore_window(void *view) {
    NSWindow *window = ((__bridge NSView *)view).window;
    if (window.isMiniaturized) {
        [window deminiaturize:nil];
    }
}
