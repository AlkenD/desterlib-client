.PHONY: ios ios-device macos android

ios:
	eval "$$(nsh-native-deps env --target aarch64-apple-ios-sim)" && nsh run --target ios

ios-device:
	./scripts/ios-device.sh

macos:
	nsh run -v

android:
	./ext/dester-native/scripts/build-java.sh
	nsh run --target android -v
