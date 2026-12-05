// Settings, Proton Drive: only where the host talks to Proton Drive (the phone; on the PC the Proton
// Drive app mirrors the library). Checking, no sync engine, the login (email, a password used once, a
// 2FA code), or connected: the account with Disconnect, that sync is being rebuilt, and Check Proton
// Drive. A login or a check that failed shows an error row with Copy log and Retry. The check is off
// while the test library is shown: that library has nothing to do with Proton Drive.
import { Button, ErrorRow, SettingGroup, SettingRow, TextField } from "../../design";
import { useApp } from "../../app/context";
import { CheckRows } from "./CheckRows";
import { SYNC_REBUILT } from "./checkWords";

export function ProtonGroup() {
  const { isMobile, proton: p, log } = useApp();
  if (!isMobile) return null;
  const status = p.proton;
  const form = p.protonForm;

  return (
    <SettingGroup title="Proton Drive" icon="sync">
      {p.error && <ErrorRow title={p.error.title} detail={p.error.detail} onCopyLog={() => void log.copyLog()} onRetry={p.error.retry} />}
      {!status ? (
        <SettingRow label="Checking the sync engine" />
      ) : !status.bundled ? (
        <SettingRow label="No sync engine" help="This build has no rclone inside, so it cannot sync." />
      ) : status.connected ? (
        <>
          <SettingRow label="Account" help={status.username}>
            <Button small variant="text" onClick={() => void p.protonLogout()} disabled={p.protonBusy !== ""}>
              Disconnect
            </Button>
          </SettingRow>
          <SettingRow label="Sync" help={SYNC_REBUILT} />
          <CheckRows />
        </>
      ) : (
        <SettingRow
          label="Connect"
          help={`The password is used once to open the session and is not stored; the app keeps only Proton's session tokens, on this phone. ${SYNC_REBUILT}`}
          stacked
        >
          <div className="ProtonLogin">
            <TextField
              aria-label="Proton email"
              placeholder="Proton email"
              inputMode="email"
              autoCapitalize="none"
              value={form.username}
              onChange={(e) => p.setProtonForm({ ...form, username: e.currentTarget.value })}
            />
            <TextField
              aria-label="Password"
              placeholder="Password"
              type="password"
              value={form.password}
              onChange={(e) => p.setProtonForm({ ...form, password: e.currentTarget.value })}
            />
            <TextField
              aria-label="2FA code"
              placeholder="2FA code (if enabled)"
              inputMode="numeric"
              value={form.twofa}
              onChange={(e) => p.setProtonForm({ ...form, twofa: e.currentTarget.value })}
            />
            <Button small onClick={() => void p.protonLogin()} disabled={p.protonBusy !== ""}>
              {p.protonBusy === "login" ? "Connecting" : "Connect"}
            </Button>
          </div>
        </SettingRow>
      )}
    </SettingGroup>
  );
}
