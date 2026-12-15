# Anneal only runs on x86-64 Linux with glibc. On other hosts:
#   docker build --platform linux/amd64 -t rustarthoolbox-anneal verification
FROM --platform=linux/amd64 ubuntu:24.04

ARG ANNEAL_VERSION=0.2.0-alpha.18

RUN apt-get update \
 && apt-get install -y --no-install-recommends \
      ca-certificates curl build-essential git bubblewrap zstd xz-utils python3 \
 && rm -rf /var/lib/apt/lists/*

# Anneal's Landlock sandbox refuses to run as root, so install and run as a user.
RUN useradd -m anneal \
 && install -d -o anneal /opt/rustup /opt/cargo /opt/anneal-cache
USER anneal

ENV RUSTUP_HOME=/opt/rustup CARGO_HOME=/opt/cargo PATH=/opt/cargo/bin:$PATH \
    XDG_CACHE_HOME=/opt/anneal-cache
RUN curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain stable
RUN cargo install --locked "cargo-anneal@${ANNEAL_VERSION}"
RUN cargo anneal setup </dev/null

WORKDIR /src
