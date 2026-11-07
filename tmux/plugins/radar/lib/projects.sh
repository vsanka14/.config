# projects.sh: the sessionizer. The panel's find shows these folders, and Enter on one opens a session for it.
#   projects FILE       write the project folders to FILE, one on each line
#   open_project DIR    go to the session of DIR; make it first with @radar-new-session when it is not there
# @radar-projects-command replaces the list with your own command. Otherwise the folders come from @radar-projects
# (DIR/* means each subfolder of DIR), and the folders that zoxide knows come first.

projects() {
  command=$(tmux show-option -gqv @radar-projects-command)
  if [ -n "$command" ]; then
    sh -c "$command" > "$1"
    return
  fi
  spec=$(tmux show-option -gqv @radar-projects)
  set -f
  for word in ${spec:-~/code/*}; do
    set +f
    case $word in '~/'*) word=$HOME/${word#'~/'} ;; esac
    case $word in
      */\*) for folder in "${word%/\*}"/*/; do [ -d "$folder" ] && printf '%s\n' "${folder%/}"; done ;;
      *) [ -d "$word" ] && printf '%s\n' "$word" ;;
    esac
  done > "$1.all"
  set +f
  {
    if [ "$(tmux show-option -gqv @radar-projects-zoxide)" != off ] && command -v zoxide >/dev/null; then
      zoxide query -l 2>/dev/null
    fi
    echo //
    cat "$1.all"
  } | awk '$0 == "//" { listed = 1; next }
    !listed { known[++k] = $0; next }
    { want[$0] = 1; folder[++n] = $0 }
    END {
      for (i = 1; i <= k; i++) if (known[i] in want && !seen[known[i]]++) print known[i]
      for (i = 1; i <= n; i++) if (!seen[folder[i]]++) print folder[i]
    }' > "$1"
  rm -f "$1.all"
}

open_project() {  # open_project DIR: sets project_session
  project_session=${1%/}
  project_session=$(printf '%s' "${project_session##*/}" | tr . _)
  tmux has-session -t "=$project_session" 2>/dev/null && return
  command=$(tmux show-option -gqv @radar-new-session)
  sh -c "${command:-tmux new-session -ds \"\$1\" -c \"\$2\"}" sh "$project_session" "$1"
}
