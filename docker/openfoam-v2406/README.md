# OpenFOAM v2406 container image

The OpenFOAM environment ORION drives, as a container image: Ubuntu 24.04 with OpenFOAM v2406
from the OpenFOAM project's package repository. Use it to run a case without WSL2, on a Linux
machine, a server or a cloud instance that has Docker or Podman.

```text
docker build -t orion-openfoam:v2406 docker/openfoam-v2406
orion run-container CASE
```

`orion run-container` runs `blockMesh` (when the case has no mesh), `checkMesh` and the solver
named by `application` in `system/controlDict`, each in its own container with the case folder
mounted at `/case`. The output of each step is in `log.<step>` in the case. Use `--image` for
another image name and `--engine podman` for Podman.

Inside the image, `foam-run COMMAND` loads the OpenFOAM environment and runs `COMMAND`:

```text
docker run --rm -v "$PWD":/case -w /case orion-openfoam:v2406 foam-run simpleFoam
```

Behind a proxy that re-signs TLS, put its CA certificate as a `.crt` file in `extra-ca/` before
building (those files are not committed), and pass the proxy with `--build-arg HTTPS_PROXY=...`.
The build downloads about 500 MB.

Checked: the sample lid-driven cavity case (`docs/examples/sample-plugin`) run in this image and
on a host with OpenFOAM v2406 gives byte-identical `U`, `p` and `phi` at all five written times.
