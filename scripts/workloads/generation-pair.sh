#!/usr/bin/env bash
# The caller supplies measure_generation. Both scopes use fresh output paths
# and identical non-entry arguments, regardless of the measurement order.
measure_generation_pair() {
    local order=$1 name=$2 compiler=$3 source=$4 project=$5
    shift 5
    local -a filtered=("$name" "$compiler" "$source" "$project" "$@")
    local -a full=("$name" "$compiler" "$source" "$project-full")
    local entries=0
    while (( $# )); do
        if [[ $1 == --entry ]]; then
            if (( $# < 2 )) || [[ -z $2 || $2 == --* ]]; then
                echo 'Missing paired generation entry name' >&2
                return 2
            fi
            entries=$((entries + 1))
            shift 2
        else
            full+=("$1")
            shift
        fi
    done
    if (( entries == 0 )); then
        echo 'Paired generation requires entry selection' >&2
        return 2
    fi
    case "$order" in
        filtered-first)
            measure_generation "${filtered[@]}" && measure_generation "${full[@]}"
            ;;
        full-first)
            measure_generation "${full[@]}" && measure_generation "${filtered[@]}"
            ;;
        *)
            echo 'Invalid paired generation order' >&2
            return 2
            ;;
    esac
}
