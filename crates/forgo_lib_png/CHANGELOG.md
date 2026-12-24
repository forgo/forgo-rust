# Changelog

Notable changes to forgo_lib_png. Versions follow [Semantic
Versioning](https://semver.org).

## Unreleased

The first release (not yet published): decoding every kind of image the
specification allows (tested on files built from it, and on PngSuite),
rejecting malformed ones for their reason, `Limits` for untrusted files, and encoding with
adaptive filters at any DEFLATE level, keeping ancillary chunks where they
were.
