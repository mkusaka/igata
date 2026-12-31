#!/bin/sh
set -eu
: "${CC:?recipe must supply compiler}"
mkdir -p target/autotools-input
cp configure.ac Makefile.am guest.c target/autotools-input/
cd target/autotools-input
autoreconf -fi
CONFIG_SITE=/dev/null ./configure --build="$(./config.guess)" --host=wasm32-unknown-wasi CC="$CC" CFLAGS=-O2 CPPFLAGS= LDFLAGS=
make -j1
