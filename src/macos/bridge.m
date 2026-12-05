#import <AppKit/AppKit.h>
#import <ApplicationServices/ApplicationServices.h>
#import <AVFoundation/AVFoundation.h>
#import <Carbon/Carbon.h>
#import <ServiceManagement/ServiceManagement.h>
#import <stdatomic.h>
#import "modifier_shortcut.h"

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

NSInteger soletrando_microphone_authorization(void) {
    return [AVCaptureDevice authorizationStatusForMediaType:AVMediaTypeAudio];
}

void soletrando_request_microphone_access(void) {
    [AVCaptureDevice requestAccessForMediaType:AVMediaTypeAudio completionHandler:^(BOOL granted) {
        (void)granted;
    }];
}

void soletrando_open_microphone_settings(void) {
    [NSWorkspace.sharedWorkspace openURL:[NSURL URLWithString:
        @"x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone"]];
}

void *soletrando_capture_start(const char *device_id, AudioCallback callback, void *context, char **error) {
    AVAuthorizationStatus status = soletrando_microphone_authorization();
    if (status == AVAuthorizationStatusNotDetermined) {
        soletrando_request_microphone_access();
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

bool soletrando_can_post_keys(void) {
    return CGPreflightPostEventAccess();
}

void soletrando_request_key_access(void) {
    CGRequestPostEventAccess();
    NSURL *settings = [NSURL URLWithString:@"x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility"];
    [NSWorkspace.sharedWorkspace openURL:settings];
}

static atomic_bool bare_a_shortcut;

bool soletrando_type_unicode(const uint16_t *text, size_t length) {
    // The injected Unicode string supplies the text. Avoid activating a binding on bare A.
    CGKeyCode key = atomic_load(&bare_a_shortcut) ? kVK_ANSI_B : kVK_ANSI_A;
    CGEventRef down = CGEventCreateKeyboardEvent(NULL, key, true);
    CGEventRef up = CGEventCreateKeyboardEvent(NULL, key, false);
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

// Earlier builds saved an index into this table. Keep its order for upgrades.
static const Shortcut legacy_shortcuts[] = {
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
    void *modifier_listener;
    UInt32 id;
    UInt32 key;
    UInt32 modifiers;
    char *label;
    bool down;
    bool configuring;
    bool toggle;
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
        if (!registration->configuring) {
            registration->callback(registration->context, down);
        } else if (!down && NSApp.modalWindow.isKeyWindow) {
            // Carbon delivers the already registered shortcut here, even in the recorder.
            [NSApp stopModalWithCode:NSModalResponseOK];
        }
    }
    return noErr;
}

static bool bind_shortcut(ShortcutRegistration *registration, UInt32 key, UInt32 modifiers, NSString *label) {
    if (registration->label && registration->key == key && registration->modifiers == modifiers) {
        return true;
    }
    EventHotKeyRef hotkey = NULL;
    SoletrandoModifierShortcut *listener = nil;
    EventHotKeyID id = {0x536f6c74, registration->id + 1};
    if (!modifiers && soletrando_modifier_name(key)) {
        listener = [[SoletrandoModifierShortcut alloc] initWithKey:key onChange:^(bool down) {
            registration->callback(registration->context, down);
        }];
        if (!listener) return false;
        listener.toggle = registration->toggle;
        listener.paused = registration->configuring;
    } else if (RegisterEventHotKey(key, modifiers, id, GetApplicationEventTarget(),
        kEventHotKeyExclusive, &hotkey) != noErr) {
        return false;
    }
    if (registration->hotkey) {
        UnregisterEventHotKey(registration->hotkey);
    }
    registration->id = id.id;
    registration->hotkey = hotkey;
    [(__bridge_transfer SoletrandoModifierShortcut *)registration->modifier_listener stop];
    registration->modifier_listener = (__bridge_retained void *)listener;
    registration->key = key;
    registration->modifiers = modifiers;
    atomic_store(&bare_a_shortcut, !modifiers && key == kVK_ANSI_A);
    free(registration->label);
    registration->label = strdup(label.UTF8String);
    return true;
}

static bool bind_legacy_shortcut(ShortcutRegistration *registration, NSInteger index) {
    Shortcut shortcut = legacy_shortcuts[index];
    return bind_shortcut(registration, shortcut.key, shortcut.modifiers,
        [NSString stringWithUTF8String:shortcut.label]);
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
    id saved = [NSUserDefaults.standardUserDefaults objectForKey:shortcut_preference];
    const NSInteger count = sizeof(legacy_shortcuts) / sizeof(legacy_shortcuts[0]);
    if ([saved isKindOfClass:NSDictionary.class]) {
        NSNumber *key = saved[@"keyCode"], *modifiers = saved[@"modifiers"];
        NSString *label = saved[@"label"];
        if ([key isKindOfClass:NSNumber.class] && key.unsignedLongLongValue <= 127 &&
            [modifiers isKindOfClass:NSNumber.class] &&
            !(modifiers.unsignedLongLongValue & ~(UInt64)(cmdKey | shiftKey | optionKey | controlKey)) &&
            [label isKindOfClass:NSString.class] && label.length) {
            bind_shortcut(registration, key.unsignedIntValue, modifiers.unsignedIntValue, label);
        }
    } else if ([saved isKindOfClass:NSNumber.class]) {
        NSInteger index = [saved integerValue];
        if (index >= 0 && index < count) bind_legacy_shortcut(registration, index);
    }
    if (!saved) bind_shortcut(registration, kVK_RightOption, 0, soletrando_modifier_name(kVK_RightOption));
    for (NSInteger index = 0; index < count && !registration->label; index++) {
        bind_legacy_shortcut(registration, index);
    }
    if (!registration->label) {
        RemoveEventHandler(registration->handler);
        free(registration);
        set_error(error, @"All Soletrando shortcuts are already in use.");
        return NULL;
    }
    *label = registration->label;
    return registration;
}

static UInt32 shortcut_modifiers(NSEventModifierFlags flags) {
    UInt32 modifiers = 0;
    if (flags & NSEventModifierFlagControl) modifiers |= controlKey;
    if (flags & NSEventModifierFlagOption) modifiers |= optionKey;
    if (flags & NSEventModifierFlagShift) modifiers |= shiftKey;
    if (flags & NSEventModifierFlagCommand) modifiers |= cmdKey;
    return modifiers;
}

static NSString *shortcut_label(UInt32 modifiers, NSString *key) {
    NSMutableArray *parts = [NSMutableArray array];
    if (modifiers & controlKey) [parts addObject:@"Ctrl"];
    if (modifiers & optionKey) [parts addObject:@"Option"];
    if (modifiers & cmdKey) [parts addObject:@"Command"];
    if (modifiers & shiftKey) [parts addObject:@"Shift"];
    if (key.length) [parts addObject:key];
    return [parts componentsJoinedByString:@" + "];
}

static NSString *shortcut_key_name(NSEvent *event) {
    static const UInt16 function_keys[] = {
        kVK_F1, kVK_F2, kVK_F3, kVK_F4, kVK_F5, kVK_F6, kVK_F7, kVK_F8, kVK_F9, kVK_F10,
        kVK_F11, kVK_F12, kVK_F13, kVK_F14, kVK_F15, kVK_F16, kVK_F17, kVK_F18, kVK_F19, kVK_F20,
    };
    for (size_t i = 0; i < sizeof(function_keys) / sizeof(function_keys[0]); ++i) {
        if (event.keyCode == function_keys[i]) {
            return [NSString stringWithFormat:@"F%zu", i + 1];
        }
    }
    NSString *characters = [event charactersByApplyingModifiers:0];
    unichar character = characters.length ? [characters characterAtIndex:0] : 0;
    switch (event.keyCode) {
        case kVK_Space: return @"Space";
        case kVK_Return: return @"Return";
        case kVK_ANSI_KeypadEnter: return @"Keypad Enter";
        case kVK_Tab: return @"Tab";
        case kVK_Delete: return @"Delete";
        case kVK_ForwardDelete: return @"Forward Delete";
        case kVK_Escape: return @"Esc";
        case kVK_LeftArrow: return @"Left";
        case kVK_RightArrow: return @"Right";
        case kVK_UpArrow: return @"Up";
        case kVK_DownArrow: return @"Down";
        case kVK_Home: return @"Home";
        case kVK_End: return @"End";
        case kVK_PageUp: return @"Page Up";
        case kVK_PageDown: return @"Page Down";
    }
    if (character && ![NSCharacterSet.controlCharacterSet characterIsMember:character]) {
        return characters.uppercaseString;
    }
    return [NSString stringWithFormat:@"Key %u", event.keyCode];
}

const char *soletrando_shortcut_configure(void *handle, char **error) {
    ShortcutRegistration *registration = handle;
    NSAlert *alert = [[NSAlert alloc] init];
    alert.messageText = @"Press your shortcut";
    alert.informativeText = @"Press and release a single key, such as Right Option, or a key combination. Esc cancels.";
    [alert addButtonWithTitle:@"Cancel"].keyEquivalent = @"\033";
    NSString *waiting = @"Waiting for keys…";
    NSTextField *status = [NSTextField labelWithString:waiting];
    status.frame = NSMakeRect(0, 0, 320, 24);
    alert.accessoryView = status;
    NSWindow *window = alert.window;
    __block NSEvent *candidate = nil;
    __block NSInteger solo = -1;
    __block bool combined = false;
    NSEventMask mask = NSEventMaskKeyDown | NSEventMaskKeyUp | NSEventMaskFlagsChanged;
    id monitor = [NSEvent addLocalMonitorForEventsMatchingMask:mask handler:^NSEvent *(NSEvent *event) {
        if (!window.isKeyWindow || event.window != window) return event;
        UInt32 modifiers = shortcut_modifiers(event.modifierFlags);
        if (event.type == NSEventTypeFlagsChanged) {
            if (candidate) return nil;
            if (soletrando_any_modifier(event.modifierFlags)) {
                if (solo < 0 && !combined && soletrando_modifier_is_alone(event.keyCode, event.modifierFlags)) {
                    solo = event.keyCode;
                } else if (solo != event.keyCode || !soletrando_modifier_is_alone(event.keyCode, event.modifierFlags)) {
                    combined = true;
                }
                status.stringValue = solo >= 0 && !combined ? soletrando_modifier_name(solo) : shortcut_label(modifiers, nil);
            } else {
                if (!combined && solo == event.keyCode &&
                    bind_shortcut(registration, event.keyCode, 0, soletrando_modifier_name(event.keyCode))) {
                    [NSApp stopModalWithCode:NSModalResponseOK];
                }
                solo = -1;
                combined = false;
                status.stringValue = waiting;
            }
        } else if (event.type == NSEventTypeKeyDown && !event.isARepeat) {
            if (event.keyCode == kVK_Escape && !modifiers) {
                [NSApp abortModal];
            } else if (!candidate) {
                solo = -1;
                combined = soletrando_any_modifier(event.modifierFlags);
                candidate = event;
                status.stringValue = shortcut_label(modifiers, shortcut_key_name(event));
            }
        } else if (event.type == NSEventTypeKeyUp && candidate && event.keyCode == candidate.keyCode) {
            UInt32 captured = shortcut_modifiers(candidate.modifierFlags);
            candidate = nil;
            combined = soletrando_any_modifier(event.modifierFlags);
            if (bind_shortcut(registration, event.keyCode, captured, status.stringValue)) {
                [NSApp stopModalWithCode:NSModalResponseOK];
            } else {
                status.stringValue = @"Shortcut in use. Try another combination.";
            }
        }
        return nil;
    }];
    if (!monitor) {
        set_error(error, @"Cannot listen for a shortcut in this window.");
        return NULL;
    }
    if (registration->down) {
        registration->down = false;
        registration->callback(registration->context, false);
    }
    NSNotificationCenter *center = NSNotificationCenter.defaultCenter;
    id deactivate = [center addObserverForName:NSApplicationDidResignActiveNotification
        object:NSApp queue:nil usingBlock:^(NSNotification *note) {
            (void)note;
            if (NSApp.modalWindow == window) [NSApp abortModal];
        }];
    registration->configuring = true;
    ((__bridge SoletrandoModifierShortcut *)registration->modifier_listener).paused = true;
    NSModalResponse response = [alert runModal];
    [center removeObserver:deactivate];
    [NSEvent removeMonitor:monitor];
    registration->down = false;
    registration->configuring = false;
    ((__bridge SoletrandoModifierShortcut *)registration->modifier_listener).paused = false;
    if (response != NSModalResponseOK) return NULL;
    [NSUserDefaults.standardUserDefaults setObject:@{
        @"keyCode": @(registration->key), @"modifiers": @(registration->modifiers),
        @"label": [NSString stringWithUTF8String:registration->label]
    } forKey:shortcut_preference];
    return registration->label;
}

void soletrando_shortcut_set_toggle(void *handle, bool toggle) {
    ShortcutRegistration *registration = handle;
    registration->toggle = toggle;
    ((__bridge SoletrandoModifierShortcut *)registration->modifier_listener).toggle = toggle;
}

void soletrando_shortcut_stop(void *handle) {
    ShortcutRegistration *registration = handle;
    if (registration->hotkey) UnregisterEventHotKey(registration->hotkey);
    [(__bridge_transfer SoletrandoModifierShortcut *)registration->modifier_listener stop];
    atomic_store(&bare_a_shortcut, false);
    RemoveEventHandler(registration->handler);
    free(registration->label);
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

void *soletrando_tray_start(TrayCallback callback, void *context, const uint8_t *icon, size_t icon_length) {
    NSData *data = [NSData dataWithBytes:icon length:icon_length];
    NSImage *image = [[NSImage alloc] initWithData:data];
    if (!image) {
        return NULL;
    }
    image.size = NSMakeSize(18, 18);
    image.template = YES;
    image.accessibilityDescription = @"Soletrando";

    SoletrandoTray *tray = [[SoletrandoTray alloc] init];
    tray.callback = callback;
    tray.context = context;
    tray.item = [NSStatusBar.systemStatusBar statusItemWithLength:NSVariableStatusItemLength];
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
