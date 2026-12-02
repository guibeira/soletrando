#import <AppKit/AppKit.h>

// Modifier keys arrive as flagsChanged, including when used without another key.
NSString *soletrando_modifier_name(unsigned short key);
bool soletrando_modifier_is_alone(unsigned short key, NSEventModifierFlags flags);
bool soletrando_any_modifier(NSEventModifierFlags flags);

@interface SoletrandoModifierShortcut : NSObject
@property(nonatomic) bool toggle;
@property(nonatomic) bool paused;
- (instancetype)initWithKey:(unsigned short)key onChange:(void (^)(bool))change;
- (void)stop;
@end
