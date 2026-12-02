#import "modifier_shortcut.h"
#import <Carbon/Carbon.h>
#import <IOKit/hidsystem/IOLLEvent.h>

typedef struct {
    unsigned short key;
    NSEventModifierFlags flag, side, opposite;
    const char *name;
} Modifier;

static const Modifier modifiers[] = {
    {kVK_Option, NSEventModifierFlagOption, NX_DEVICELALTKEYMASK, NX_DEVICERALTKEYMASK, "Left Option"},
    {kVK_RightOption, NSEventModifierFlagOption, NX_DEVICERALTKEYMASK, NX_DEVICELALTKEYMASK, "Right Option"},
    {kVK_Control, NSEventModifierFlagControl, NX_DEVICELCTLKEYMASK, NX_DEVICERCTLKEYMASK, "Left Control"},
    {kVK_RightControl, NSEventModifierFlagControl, NX_DEVICERCTLKEYMASK, NX_DEVICELCTLKEYMASK, "Right Control"},
    {kVK_Command, NSEventModifierFlagCommand, NX_DEVICELCMDKEYMASK, NX_DEVICERCMDKEYMASK, "Left Command"},
    {kVK_RightCommand, NSEventModifierFlagCommand, NX_DEVICERCMDKEYMASK, NX_DEVICELCMDKEYMASK, "Right Command"},
    {kVK_Shift, NSEventModifierFlagShift, NX_DEVICELSHIFTKEYMASK, NX_DEVICERSHIFTKEYMASK, "Left Shift"},
    {kVK_RightShift, NSEventModifierFlagShift, NX_DEVICERSHIFTKEYMASK, NX_DEVICELSHIFTKEYMASK, "Right Shift"},
    {kVK_Function, NSEventModifierFlagFunction, 0, 0, "Fn / Globe"},
};
static const NSEventModifierFlags gesture_flags = NSEventModifierFlagOption | NSEventModifierFlagControl |
    NSEventModifierFlagCommand | NSEventModifierFlagShift | NSEventModifierFlagFunction;

static const Modifier *modifier_for_key(unsigned short key) {
    for (size_t i = 0; i < sizeof(modifiers) / sizeof(modifiers[0]); ++i) {
        if (modifiers[i].key == key) return &modifiers[i];
    }
    return NULL;
}

NSString *soletrando_modifier_name(unsigned short key) {
    const Modifier *m = modifier_for_key(key);
    return m ? [NSString stringWithUTF8String:m->name] : nil;
}

static bool is_down(const Modifier *m, NSEventModifierFlags flags) {
    if (flags & (m->side | m->opposite)) return (flags & m->side) != 0;
    return (flags & m->flag) != 0;
}

bool soletrando_modifier_is_alone(unsigned short key, NSEventModifierFlags flags) {
    const Modifier *m = modifier_for_key(key);
    return m && (flags & gesture_flags) == m->flag && !(flags & m->opposite);
}

bool soletrando_any_modifier(NSEventModifierFlags flags) {
    return (flags & gesture_flags) != 0;
}

// Only compare activity counts. The shortcut never needs to read what someone types.
static uint32_t other_input_count(void) {
    CGEventSourceStateID source = kCGEventSourceStateCombinedSessionState;
    return CGEventSourceCounterForEventType(source, kCGEventKeyDown) +
        CGEventSourceCounterForEventType(source, kCGEventLeftMouseDown) +
        CGEventSourceCounterForEventType(source, kCGEventRightMouseDown) +
        CGEventSourceCounterForEventType(source, kCGEventOtherMouseDown);
}

@implementation SoletrandoModifierShortcut {
    const Modifier *_modifier;
    void (^_change)(bool);
    id _global, _local;
    CFMachPortRef _tap;
    CFRunLoopSourceRef _source;
    NSTimer *_delay;
    uint32_t _initialInput;
    bool _pressed, _eligible, _active;
}

// Observe modifier transitions before another app handles the event. Never consume an event.
static CGEventRef modifier_event(CGEventTapProxy proxy, CGEventType type, CGEventRef event, void *context) {
    (void)proxy;
    SoletrandoModifierShortcut *listener = (__bridge SoletrandoModifierShortcut *)context;
    if (type == kCGEventTapDisabledByTimeout || type == kCGEventTapDisabledByUserInput) {
        [listener resetGesture];
        CGEventTapEnable(listener->_tap, true);
    } else if (type == kCGEventFlagsChanged) {
        [listener flagsChanged:[NSEvent eventWithCGEvent:event]];
    }
    return event;
}

- (instancetype)initWithKey:(unsigned short)key onChange:(void (^)(bool))change {
    if (!(self = [super init])) return nil;
    _modifier = modifier_for_key(key);
    _change = [change copy];
    if (AXIsProcessTrusted() || CGPreflightListenEventAccess()) {
        _tap = CGEventTapCreate(kCGSessionEventTap, kCGHeadInsertEventTap, kCGEventTapOptionListenOnly,
            CGEventMaskBit(kCGEventFlagsChanged), modifier_event, (__bridge void *)self);
    }
    if (_tap) {
        _source = CFMachPortCreateRunLoopSource(NULL, _tap, 0);
        if (!_source) { [self stop]; return nil; }
        CFRunLoopAddSource(CFRunLoopGetMain(), _source, kCFRunLoopCommonModes);
        return self;
    }
    // Use AppKit's local and global modifier notifications when a tap is unavailable.
    __weak typeof(self) weakSelf = self;
    _global = [NSEvent addGlobalMonitorForEventsMatchingMask:NSEventMaskFlagsChanged handler:^(NSEvent *e) {
        [weakSelf flagsChanged:e];
    }];
    _local = [NSEvent addLocalMonitorForEventsMatchingMask:NSEventMaskFlagsChanged handler:^NSEvent *(NSEvent *e) {
        [weakSelf flagsChanged:e];
        return e;
    }];
    if (!_global || !_local) { [self stop]; return nil; }
    return self;
}
- (void)resetGesture {
    [_delay invalidate];
    _delay = nil;
    if (_active) _change(false);
    _pressed = _eligible = _active = false;
}
- (void)setPaused:(bool)paused {
    [self resetGesture];
    _paused = paused;
}
- (void)setToggle:(bool)toggle {
    if (toggle != _toggle) [self resetGesture];
    _toggle = toggle;
}
- (void)flagsChanged:(NSEvent *)event {
    if (_paused) return;
    if (event.keyCode != _modifier->key) {
        _eligible = false;
        return;
    }
    bool pressed = is_down(_modifier, event.modifierFlags);
    if (pressed == _pressed) return;
    if (!pressed) {
        if (_toggle && _eligible && _initialInput == other_input_count()) {
            _change(true);
            _change(false);
        }
        [self resetGesture];
        return;
    }
    _pressed = true;
    _eligible = soletrando_modifier_is_alone(event.keyCode, event.modifierFlags);
    if (!_eligible) return;
    _initialInput = other_input_count();
    if (_toggle) return; // A clean tap toggles on release, after ruling out a chord.
    _delay = [NSTimer timerWithTimeInterval:0.3 repeats:NO block:^(NSTimer *timer) {
        (void)timer;
        if (self->_eligible && self->_initialInput == other_input_count()) {
            self->_active = true;
            self->_change(true);
        }
    }];
    [NSRunLoop.mainRunLoop addTimer:_delay forMode:NSRunLoopCommonModes];
}
- (void)stop {
    self.paused = true;
    if (_source) {
        CFRunLoopSourceInvalidate(_source);
        CFRelease(_source);
        _source = NULL;
    }
    if (_tap) {
        CFMachPortInvalidate(_tap);
        CFRelease(_tap);
        _tap = NULL;
    }
    if (_local) [NSEvent removeMonitor:_local];
    if (_global) [NSEvent removeMonitor:_global];
    _local = _global = nil;
}
@end
