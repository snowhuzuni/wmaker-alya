#!/usr/bin/env fish
# Dasselbe wie installieren.sh, zum Start aus fish. Es gibt nur einen Ablauf, damit beide nie auseinanderlaufen.
# Optionen: ./installieren.fish --help
set -l hier (path dirname (path resolve (status filename)))
# cargo, das nur in fish bekannt ist (fish_add_path), muss auch das Skript finden.
set -gx PATH $PATH
exec sh $hier/installieren.sh $argv
