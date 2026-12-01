import datetime
import hashlib
import plistlib
import subprocess
import sys
from pathlib import Path

app_plist, archive, profile, identity, entitlements = map(Path, sys.argv[1:])
info = plistlib.loads(app_plist.read_bytes())
for key in ("NSCameraUsageDescription", "NSLocalNetworkUsageDescription", "NSBonjourServices",
            "NSMicrophoneUsageDescription", "NSSpeechRecognitionUsageDescription"):
    if not info.get(key):
        sys.exit(f"The app is missing {key}.")
bundle_id = info["CFBundleIdentifier"]
properties = {
    "ApplicationPath": "Applications/Mousse.app",
    **{
        key: info[key]
        for key in ("CFBundleIdentifier", "CFBundleShortVersionString", "CFBundleVersion")
    },
}

if str(profile) != ".":
    signing_profile = plistlib.loads(subprocess.check_output(
        ["security", "cms", "-D", "-i", str(profile)]
    ))
    team, = signing_profile["TeamIdentifier"]
    prefix, = signing_profile["ApplicationIdentifierPrefix"]
    app_id = f"{prefix}.{bundle_id}"
    allowed = signing_profile["Entitlements"]
    valid_id = allowed["application-identifier"] in (app_id, f"{prefix}.*")
    certificates = {hashlib.sha1(cert).hexdigest().upper()
                    for cert in signing_profile["DeveloperCertificates"]}
    store = allowed.get("beta-reports-active", False)
    if (not valid_id or str(identity).upper() not in certificates
            or not (signing_profile.get("ProvisionedDevices") or (store and allowed["application-identifier"] == app_id))
            or signing_profile["ExpirationDate"] <= datetime.datetime.now(datetime.timezone.utc).replace(tzinfo=None)):
        sys.exit("Use a current development, ad hoc, or App Store profile for this bundle and signing identity.")
    sign = {
        "application-identifier": app_id,
        "com.apple.developer.team-identifier": team,
        "get-task-allow": allowed.get("get-task-allow", False),
    }
    if store:
        sign["beta-reports-active"] = True
    entitlements.write_bytes(plistlib.dumps(sign))
    properties.update(Team=team, SigningIdentity=str(identity))

archive.write_bytes(plistlib.dumps({
    "ArchiveVersion": 2,
    "Name": "Mousse",
    "SchemeName": "Mousse",
    "CreationDate": datetime.datetime.now(datetime.timezone.utc).replace(tzinfo=None),
    "ApplicationProperties": properties,
}))
