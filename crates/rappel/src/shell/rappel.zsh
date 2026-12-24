if [[ -o interactive && $PS1 != *']133;'* && ${precmd_functions[*]-} != *__rappel_precmd* ]]; then
    __rappel_precmd() {
        local code=$?
        emulate -L zsh
        printf '\e]133;D;%s\a' "$code"
        if [[ $PS1 != *']133;A'* ]]; then
            PS1=$'%{\e]133;A\a%}'"$PS1"$'%{\e]133;B\a%}'
        fi
        local LC_ALL=C dir=$PWD out= c
        local -i i
        for (( i = 1; i <= ${#dir}; i++ )); do
            c=${dir[i]}
            case $c in
                ([%?#] | [[:cntrl:]]) printf -v c '%%%02X' "'$c" ;;
            esac
            out+=$c
        done
        printf '\e]7;file://%s%s\a' "$HOST" "$out"
    }
    __rappel_preexec() {
        printf '\e]133;C\a'
    }
    precmd_functions+=(__rappel_precmd)
    preexec_functions+=(__rappel_preexec)
fi
if [[ -o interactive ]] && (( ! $+functions[ssh] )); then
    function ssh {
        if [[ ${TERM-} == xterm-rappel ]]; then
            TERM=xterm-256color command ssh "$@"
        else
            command ssh "$@"
        fi
    }
fi
