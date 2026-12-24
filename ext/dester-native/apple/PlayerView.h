#ifndef PlayerView_h
#define PlayerView_h

#include <TargetConditionals.h>

#if TARGET_OS_OSX
#import <AppKit/AppKit.h>
typedef NSView PlayerView;
#else
#import <UIKit/UIKit.h>
typedef UIView PlayerView;
#endif

#endif
