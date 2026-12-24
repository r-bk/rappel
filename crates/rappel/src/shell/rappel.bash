if [[ $- == *i* && $PS1 != *']133;'* && ${PROMPT_COMMAND[*]-} != *__rappel_prompt* ]] &&
    (( BASH_VERSINFO[0] * 100 + BASH_VERSINFO[1] >= 501 )); then
    __rappel_prompt() {
        if [[ $PS1 != *']133;A'* ]]; then
            PS1='\[\e]133;D;$?\a\e]133;A\a\]'"$PS1"'\[\e]133;B\a\]'
        fi
        if [[ ${PS0-} != *']133;C'* ]]; then
            PS0='\e]133;C\a'"${PS0-}"
        fi
        local LC_ALL=C dir=$PWD out= c i
        for (( i = 0; i < ${#dir}; i++ )); do
            c=${dir:i:1}
            case $c in
                [%?#] | [[:cntrl:]]) printf -v c '%%%02X' "'$c" ;;
            esac
            out+=$c
        done
        printf '\e]7;file://%s%s\a' "$HOSTNAME" "$out"
    }
    PROMPT_COMMAND+=(__rappel_prompt)
fi
if [[ $- == *i* ]] && ! declare -F ssh >/dev/null; then
    function ssh {
        [[ ${TERM-} != xterm-rappel ]] || local -x TERM=xterm-256color
        command ssh "$@"
    }
fi
