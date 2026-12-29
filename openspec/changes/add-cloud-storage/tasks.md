## 1. Sign-in
- [ ] 1.1 Verify against a test installation: public client, PKCE, loopback redirect, audience for Rustdrive, refresh
- [ ] 1.2 `cybermind-cloud`: sign-in, refresh and sign-out, tested with a fake identity service, including wrong state and expired tokens
- [ ] 1.3 Desktop: system browser, loopback, device code, keychain
- [ ] 1.4 "Connect to Cyberdyne" and "Disconnect", as the only entry to the cloud
- [ ] 1.5 Web: redirect that brings the open map back

## 2. Files
- [ ] 2.1 Rustdrive client: folders, open, save, versions, tested with a fake server
- [ ] 2.2 Open and Save to Cloud dialogs, state of the cloud copy in the title bar
- [ ] 2.3 Offline changes, conflicts, and messages for missing access and full storage
- [ ] 2.4 Version list with preview and restore

## 3. Finish
- [ ] 3.1 Test that an app that is not connected sends nothing and shows nothing about servers, also in a build without addresses
- [ ] 3.2 Propose `If-Match` for uploads to Rustdrive
- [ ] 3.3 README: privacy, self-hosting, setup of the client and origins
- [ ] 3.4 Security review of token handling
