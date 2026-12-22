# The OpenFOAM environment ORION drives, as a container image (INT-16): Ubuntu 24.04 with
# OpenFOAM v2406 from the OpenFOAM project's own package repository, and `foam-run`, which
# sources the OpenFOAM environment and runs the command it is given.
#
#   docker build -t orion-openfoam:v2406 docker/openfoam-v2406
#   orion run-container CASE --image orion-openfoam:v2406
#
# Behind a proxy that re-signs TLS, put the proxy's CA certificate (a .crt file) in extra-ca/
# before building, and pass the proxy to the build with --build-arg HTTPS_PROXY=...
ARG BASE=ubuntu:24.04
FROM ${BASE}
ARG OPENFOAM_PACKAGE=openfoam2406-default
ENV DEBIAN_FRONTEND=noninteractive
COPY extra-ca/ /usr/local/share/ca-certificates/
RUN apt-get update \
 && apt-get install -y ca-certificates curl gnupg \
 && update-ca-certificates \
 && curl -fsSL https://dl.openfoam.com/pubkey.gpg -o /etc/apt/trusted.gpg.d/openfoam.asc \
 && echo "deb https://dl.openfoam.com/repos/deb noble main" > /etc/apt/sources.list.d/openfoam.list \
 && apt-get update \
 && apt-get install -y ${OPENFOAM_PACKAGE} \
 && rm -rf /var/lib/apt/lists/*
# A run as root inside the container (the default on some hosts) is allowed for MPI.
ENV OMPI_ALLOW_RUN_AS_ROOT=1 OMPI_ALLOW_RUN_AS_ROOT_CONFIRM=1 OMPI_MCA_rmaps_base_oversubscribe=1
COPY foam-run /usr/local/bin/foam-run
RUN chmod 0755 /usr/local/bin/foam-run
WORKDIR /case
CMD ["foam-run", "bash"]
