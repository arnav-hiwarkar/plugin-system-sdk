# Check a suite against a saved host profile

Export a profile from the SDK you want to check.

```sh
craft-ext capabilities --for filmcraft --json > filmcraft.json
```

In Studio, open **Build suite…**, add packages and choose **Simulate host profile…**.
Select the JSON file. Each entry shows the simulated host, its verdict and reason,
required and optional capabilities, and any saved-state editor and schema.
**Compatible** means the profile meets the requirements. **Fallback** explains
which optional feature is unavailable. **Refused** explains what blocks that entry.
The usual host menu and selection hints remain visible below the report.

**Clear simulation** or leave the designer to forget the profile. Canceling the
picker keeps the previous result. An invalid or oversized file clears it.
Studio reads the selected file once and saves no profile or path. This check
describes SDK support. It does not probe the GPU, enable packages, grant
permissions, change suite bytes or block saving.
