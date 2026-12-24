
#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

BUNDLE_ID="$(python3 -c 'import json; print(json.load(open("nsh.json"))["id"])')"

echo "→ Finding physical iOS device"

DEVICE="$(xcrun xcdevice list 2>/dev/null | python3 -c '
import json, sys

devices = json.load(sys.stdin)
found = [
    d for d in devices
    if d.get("platform") == "com.apple.platform.iphoneos"
    and d.get("simulator") is False
    and d.get("available") is True
]

if not found:
    sys.exit("No available physical iOS device found.")

if len(found) > 1:
    print("Multiple physical devices found:", file=sys.stderr)
    for d in found:
        print("  {} ({})".format(d.get("name"), d.get("identifier")), file=sys.stderr)
    sys.exit("Connect only the device you want to use.")

print(found[0]["identifier"])
')"

echo "  Device: $DEVICE"

echo "→ Finding Apple Development signing identity"

IDENTITIES="$(security find-identity -v -p codesigning 2>/dev/null || true)"

if ! printf '%s\n' "$IDENTITIES" | grep -q 'Apple Development:'; then
    echo "No valid Apple Development certificate found."
    echo "Check Xcode → Settings → Accounts."
    exit 1
fi

echo "→ Finding Apple Development team"

TEAM_ID="$(defaults read com.apple.dt.Xcode IDEProvisioningTeamByIdentifier 2>/dev/null |
python3 -c '
import re, sys

data = sys.stdin.read()
teams = set()

for block in re.findall(r"\{([^{}]*)\}", data):
    match = re.search(r"teamID\s*=\s*([A-Z0-9]{10})", block)
    if match:
        teams.add(match.group(1))

if not teams:
    sys.exit("No Apple Developer teams found in Xcode preferences.")

if len(teams) > 1:
    sys.stderr.write("Multiple Apple Developer teams found:\n")
    for team in sorted(teams):
        sys.stderr.write("  " + team + "\n")
    sys.exit("Cannot choose a team automatically.")

print(next(iter(teams)))
')"

echo "  Team: $TEAM_ID"

OUT_DIR="$(mktemp -d "${TMPDIR:-/tmp}/dester-ios.XXXXXX")"
PROJECT="$OUT_DIR/ProvisioningProbe.xcodeproj"
DERIVED="$OUT_DIR/DerivedData"
PACKAGE_DIR="$OUT_DIR/package"

cleanup() {
    rm -rf "$OUT_DIR"
}
trap cleanup EXIT

mkdir -p "$PROJECT/xcshareddata/xcschemes" "$PACKAGE_DIR"

echo "→ Preparing automatic iOS signing"

cat > "$OUT_DIR/ProvisioningProbe.swift" <<'SWIFT'
import SwiftUI

@main
struct ProvisioningProbeApp: App {
    var body: some Scene {
        WindowGroup {
            Text("Provisioning")
        }
    }
}
SWIFT

cat > "$PROJECT/project.pbxproj" <<'PBX'
{
  archiveVersion = 1;
  classes = {};
  objectVersion = 56;
  objects = {

    111111111111111111111111 = {
      isa = PBXProject;
      attributes = {
        BuildIndependentTargetsInParallel = 1;
        LastUpgradeCheck = 2700;
      };
      buildConfigurationList = BBBBBBBBBBBBBBBBBBBBBBBB;
      compatibilityVersion = "Xcode 14.0";
      developmentRegion = en;
      mainGroup = 666666666666666666666666;
      productRefGroup = 777777777777777777777777;
      projectDirPath = "";
      projectRoot = "";
      targets = (222222222222222222222222);
    };

    222222222222222222222222 = {
      isa = PBXNativeTarget;
      buildConfigurationList = EEEEEEEEEEEEEEEEEEEEEEEE;
      buildPhases = (
        888888888888888888888888,
        999999999999999999999999,
        AAAAAAAAAAAAAAAAAAAAAAAA,
      );
      buildRules = ();
      dependencies = ();
      name = ProvisioningProbe;
      productName = ProvisioningProbe;
      productReference = 555555555555555555555555;
      productType = "com.apple.product-type.application";
    };

    333333333333333333333333 = {
      isa = PBXBuildFile;
      fileRef = 444444444444444444444444;
    };

    444444444444444444444444 = {
      isa = PBXFileReference;
      lastKnownFileType = sourcecode.swift;
      path = ProvisioningProbe.swift;
      sourceTree = "<group>";
    };

    555555555555555555555555 = {
      isa = PBXFileReference;
      explicitFileType = wrapper.application;
      includeInIndex = 0;
      path = ProvisioningProbe.app;
      sourceTree = BUILT_PRODUCTS_DIR;
    };

    666666666666666666666666 = {
      isa = PBXGroup;
      children = (
        444444444444444444444444,
        777777777777777777777777,
      );
      sourceTree = "<group>";
    };

    777777777777777777777777 = {
      isa = PBXGroup;
      children = (555555555555555555555555);
      name = Products;
      sourceTree = "<group>";
    };

    888888888888888888888888 = {
      isa = PBXSourcesBuildPhase;
      buildActionMask = 2147483647;
      files = (333333333333333333333333);
      runOnlyForDeploymentPostprocessing = 0;
    };

    999999999999999999999999 = {
      isa = PBXFrameworksBuildPhase;
      buildActionMask = 2147483647;
      files = ();
      runOnlyForDeploymentPostprocessing = 0;
    };

    AAAAAAAAAAAAAAAAAAAAAAAA = {
      isa = PBXResourcesBuildPhase;
      buildActionMask = 2147483647;
      files = ();
      runOnlyForDeploymentPostprocessing = 0;
    };

    BBBBBBBBBBBBBBBBBBBBBBBB = {
      isa = XCConfigurationList;
      buildConfigurations = (
        CCCCCCCCCCCCCCCCCCCCCCCC,
        DDDDDDDDDDDDDDDDDDDDDDDD,
      );
      defaultConfigurationIsVisible = 0;
      defaultConfigurationName = Release;
    };

    CCCCCCCCCCCCCCCCCCCCCCCC = {
      isa = XCBuildConfiguration;
      buildSettings = {
        SDKROOT = iphoneos;
        IPHONEOS_DEPLOYMENT_TARGET = 15.0;
      };
      name = Debug;
    };

    DDDDDDDDDDDDDDDDDDDDDDDD = {
      isa = XCBuildConfiguration;
      buildSettings = {
        SDKROOT = iphoneos;
        IPHONEOS_DEPLOYMENT_TARGET = 15.0;
      };
      name = Release;
    };

    EEEEEEEEEEEEEEEEEEEEEEEE = {
      isa = XCConfigurationList;
      buildConfigurations = (
        FFFFFFFFFFFFFFFFFFFFFFFF,
        000000000000000000000001,
      );
      defaultConfigurationIsVisible = 0;
      defaultConfigurationName = Release;
    };

    FFFFFFFFFFFFFFFFFFFFFFFF = {
      isa = XCBuildConfiguration;
      buildSettings = {
        CODE_SIGN_STYLE = Automatic;
        CODE_SIGN_IDENTITY = "Apple Development";
        GENERATE_INFOPLIST_FILE = YES;
        INFOPLIST_KEY_UILaunchScreen_Generation = YES;
        IPHONEOS_DEPLOYMENT_TARGET = 15.0;
        PRODUCT_NAME = "$(TARGET_NAME)";
        SDKROOT = iphoneos;
        SUPPORTED_PLATFORMS = iphoneos;
        SWIFT_VERSION = 5.0;
        TARGETED_DEVICE_FAMILY = "1,2";
      };
      name = Debug;
    };

    000000000000000000000001 = {
      isa = XCBuildConfiguration;
      buildSettings = {
        CODE_SIGN_STYLE = Automatic;
        CODE_SIGN_IDENTITY = "Apple Development";
        GENERATE_INFOPLIST_FILE = YES;
        INFOPLIST_KEY_UILaunchScreen_Generation = YES;
        IPHONEOS_DEPLOYMENT_TARGET = 15.0;
        PRODUCT_NAME = "$(TARGET_NAME)";
        SDKROOT = iphoneos;
        SUPPORTED_PLATFORMS = iphoneos;
        SWIFT_VERSION = 5.0;
        TARGETED_DEVICE_FAMILY = "1,2";
      };
      name = Release;
    };
  };
  rootObject = 111111111111111111111111;
}
PBX

cat > "$PROJECT/xcshareddata/xcschemes/ProvisioningProbe.xcscheme" <<'XML'
<?xml version="1.0" encoding="UTF-8"?>
<Scheme
   LastUpgradeVersion = "2700"
   version = "1.7">
   <BuildAction parallelizeBuildables = "YES" buildImplicitDependencies = "YES">
      <BuildActionEntries>
         <BuildActionEntry buildForTesting = "YES" buildForRunning = "YES"
            buildForProfiling = "YES" buildForArchiving = "YES" buildForAnalyzing = "YES">
            <BuildableReference
               BuildableIdentifier = "primary"
               BlueprintIdentifier = "222222222222222222222222"
               BuildableName = "ProvisioningProbe.app"
               BlueprintName = "ProvisioningProbe"
               ReferencedContainer = "container:ProvisioningProbe.xcodeproj">
            </BuildableReference>
         </BuildActionEntry>
      </BuildActionEntries>
   </BuildAction>
   <TestAction buildConfiguration = "Debug" shouldUseLaunchSchemeArgsEnv = "YES"/>
   <LaunchAction buildConfiguration = "Debug" launchStyle = "0"
      useCustomWorkingDirectory = "NO" ignoresPersistentStateOnLaunch = "NO"
      debugDocumentVersioning = "YES" debugServiceExtension = "internal"
      allowLocationSimulation = "YES">
      <BuildableProductRunnable runnableDebuggingMode = "0">
         <BuildableReference
            BuildableIdentifier = "primary"
            BlueprintIdentifier = "222222222222222222222222"
            BuildableName = "ProvisioningProbe.app"
            BlueprintName = "ProvisioningProbe"
            ReferencedContainer = "container:ProvisioningProbe.xcodeproj">
         </BuildableReference>
      </BuildableProductRunnable>
   </LaunchAction>
   <ProfileAction buildConfiguration = "Release" shouldUseLaunchSchemeArgsEnv = "YES"
      savedToolIdentifier = "" useCustomWorkingDirectory = "NO"
      debugDocumentVersioning = "YES">
      <BuildableProductRunnable runnableDebuggingMode = "0">
         <BuildableReference
            BuildableIdentifier = "primary"
            BlueprintIdentifier = "222222222222222222222222"
            BuildableName = "ProvisioningProbe.app"
            BlueprintName = "ProvisioningProbe"
            ReferencedContainer = "container:ProvisioningProbe.xcodeproj">
         </BuildableReference>
      </BuildableProductRunnable>
   </ProfileAction>
   <AnalyzeAction buildConfiguration = "Debug"/>
   <ArchiveAction buildConfiguration = "Release" revealInOrganizer = "YES"/>
</Scheme>
XML

echo "→ Asking Xcode to reuse or create the development profile"

xcodebuild \
    -project "$PROJECT" \
    -scheme ProvisioningProbe \
    -configuration Debug \
    -destination "id=$DEVICE" \
    -derivedDataPath "$DERIVED" \
    -allowProvisioningUpdates \
    -allowProvisioningDeviceRegistration \
    CODE_SIGN_STYLE=Automatic \
    CODE_SIGN_IDENTITY="Apple Development" \
    DEVELOPMENT_TEAM="$TEAM_ID" \
    PRODUCT_BUNDLE_IDENTIFIER="$BUNDLE_ID" \
    build

PROBE_APP="$DERIVED/Build/Products/Debug-iphoneos/ProvisioningProbe.app"
PROFILE="$PROBE_APP/embedded.mobileprovision"

if [[ ! -f "$PROFILE" ]]; then
    echo "Xcode did not produce an embedded provisioning profile."
    exit 1
fi

echo "→ Identifying the certificate used by Xcode"

(
    cd "$OUT_DIR"
    codesign -d --extract-certificates "$PROBE_APP" >/dev/null 2>&1
)

if [[ ! -f "$OUT_DIR/codesign0" ]]; then
    echo "Could not extract the signing certificate from ProvisioningProbe."
    exit 1
fi

SIGN_IDENTITY="$(
    openssl x509 \
        -inform DER \
        -in "$OUT_DIR/codesign0" \
        -noout \
        -fingerprint \
        -sha1 |
    sed 's/.*=//; s/://g' |
    tr '[:lower:]' '[:upper:]'
)"

IDENTITIES="$(security find-identity -v -p codesigning 2>/dev/null)"

if ! grep -Fq "$SIGN_IDENTITY" <<< "$IDENTITIES"; then
    echo "Xcode's signing certificate is not a valid installed identity."
    exit 1
fi

echo "→ Using signing fingerprint: $SIGN_IDENTITY"

if [[ -z "$SIGN_IDENTITY" ]]; then
    echo "Could not determine the signing identity used by Xcode."
    exit 1
fi

echo "→ Using Xcode signing identity: $SIGN_IDENTITY"

PROFILE_COPY="$OUT_DIR/Dester.mobileprovision"
cp "$PROFILE" "$PROFILE_COPY"

echo "→ Packaging Dester"

nsh package \
    --target ios \
    --sign "$SIGN_IDENTITY" \
    --profile "$PROFILE_COPY" \
    --out "$PACKAGE_DIR"

IPAS=("$PACKAGE_DIR"/*.ipa)

if [[ ${#IPAS[@]} -ne 1 || ! -f "${IPAS[0]}" ]]; then
    echo "Expected one IPA in $PACKAGE_DIR"
    exit 1
fi

IPA="${IPAS[0]}"

echo "→ Embedding VLCKit"
nsh-native-deps embed "$IPA" --sign "$SIGN_IDENTITY"

echo "→ Extracting app"

EXTRACT_DIR="$OUT_DIR/extracted"
mkdir -p "$EXTRACT_DIR"
ditto -x -k "$IPA" "$EXTRACT_DIR"

APPS=("$EXTRACT_DIR"/Payload/*.app)

if [[ ${#APPS[@]} -ne 1 || ! -d "${APPS[0]}" ]]; then
    echo "Expected one app in IPA"
    exit 1
fi

APP="${APPS[0]}"

echo "→ Installing on $DEVICE"

xcrun devicectl device install app \
    --device "$DEVICE" \
    "$APP"

echo "→ Launching Dester"

xcrun devicectl device process launch \
    --device "$DEVICE" \
    "$BUNDLE_ID"

echo "✓ Dester installed and launched"
