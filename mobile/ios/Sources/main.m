#import <UIKit/UIKit.h>
#import "bindings.h"

int main(int argc, char *argv[]) {
    (void)argc;
    (void)argv;
    dispatch_async(dispatch_get_main_queue(), ^{
        [UIApplication sharedApplication].idleTimerDisabled = YES;
    });
    main_rs();
    return 0;
}
