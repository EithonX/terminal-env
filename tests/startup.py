#!/usr/bin/env python3
"""Exercise startup behavior in isolated homes without installing dependencies."""
import os
from pathlib import Path
import pty
import shutil
import subprocess
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
ZSH = shutil.which("zsh")


def write_tool(path, code):
    path.write_text("#!/bin/sh\n" + code)
    path.chmod(0o755)


def run_zsh(code, env):
    result = subprocess.run([ZSH, "-dfc", code], env=env, text=True, capture_output=True, timeout=10)
    assert result.returncode == 0, result.stderr
    return result.stdout


if ZSH:
    with tempfile.TemporaryDirectory(prefix="velm-startup-") as directory:
        home = Path(directory)
        cache = home / ".cache"
        config = home / ".config"
        bin_dir = home / "bin"
        bin_dir.mkdir()
        (config / "oh-my-posh").mkdir(parents=True)
        (config / "oh-my-posh/velm.omp.json").write_text("{}")
        env = dict(os.environ, HOME=str(home), XDG_CACHE_HOME=str(cache), XDG_CONFIG_HOME=str(config),
                   PATH=str(bin_dir) + os.pathsep + os.environ["PATH"], TERM="xterm-256color", TE_ROOT=str(ROOT))
        env.pop("NO_COLOR", None)
        completion_dump = cache / "zsh/zcompdump-"
        version = run_zsh('print -r -- "$ZSH_VERSION"', env).strip()
        completion_dump = Path(str(completion_dump) + version)
        completion_dump.parent.mkdir(parents=True)
        completion_dump.write_text("fixture\n")
        old = time.time() - 172800
        os.utime(completion_dump, (old, old))
        # An unchanged dump is deliberate: real compinit does not rewrite it.
        (home / "compinit").write_text('print -r -- "$*" >> "$HOME/compinit.log"\n')
        completion = 'fpath=("$HOME" $fpath); source "$TE_ROOT/dot_config/zsh/conf.d/30-completion.zsh"'
        run_zsh(completion, env)
        run_zsh(completion, env)
        calls = (home / "compinit.log").read_text().splitlines()
        assert calls[0].startswith("-i -d "), calls
        assert calls[1].startswith("-C -d "), calls

        prompt = 'source "$TE_ROOT/dot_config/zsh/conf.d/90-prompt.zsh"; print -r -- "$PROMPT"'
        for output, exit_code in (("", 0), ("PROMPT=untrusted", 1), ("", 1)):
            write_tool(bin_dir / "oh-my-posh", f"printf '%s' '{output}'\nexit {exit_code}\n")
            rendered = run_zsh(prompt, env)
            assert "│" in rendered and "untrusted" not in rendered, rendered
        write_tool(bin_dir / "oh-my-posh", "printf '%s' 'PROMPT=initialized'\n")
        assert run_zsh(prompt, env).strip() == "initialized"

        env["FZF_DEFAULT_OPTS"] = "--exact"
        env.pop("VELM_FZF_OPTS", None)
        # TERM=dumb avoids invoking installed fuzzy-finder integrations.
        env["TERM"] = "dumb"
        options = run_zsh('source "$TE_ROOT/dot_config/zsh/conf.d/40-tools.zsh"; '
                          'source "$TE_ROOT/dot_config/zsh/conf.d/40-tools.zsh"; print -r -- "$FZF_DEFAULT_OPTS"', env)
        assert options.count("--style=minimal") == 1 and "--exact" in options, options

        # Change-driven prompt context caching: repeated prompts avoid re-forking,
        # while creating/editing a project manifest invalidates immediately.
        ctx_proj = home / "ctx-proj"
        ctx_proj.mkdir()
        ctx_bin = home / ".local/bin"
        ctx_bin.mkdir(parents=True, exist_ok=True)
        write_tool(ctx_bin / "velm-context",
                   'printf x >> "$HOME/ctx-calls.log"\n'
                   'if [ -f .nvmrc ]; then printf "normal\\tnode %s\\n" "$(cat .nvmrc)"; else printf "normal\\t\\n"; fi\n')
        ctx_out = run_zsh(
            'cd "$HOME/ctx-proj"; source "$TE_ROOT/dot_config/zsh/conf.d/90-prompt.zsh"; '
            'set_poshcontext; set_poshcontext; '
            'c1=$(wc -c < "$HOME/ctx-calls.log" | tr -d " "); '
            'printf "22\\n" > .nvmrc; set_poshcontext; '
            'c2=$(wc -c < "$HOME/ctx-calls.log" | tr -d " "); '
            'print -r -- "${c1}|${c2}|${VELM_PROJECT_CONTEXT}"',
            env,
        ).strip()
        assert ctx_out == "1|2|node 22", ctx_out

        # Editing a parent-directory manifest inside a Git repo must invalidate immediately.
        parent_repo = home / "parent-repo"
        nested_sub = parent_repo / "apps" / "api"
        nested_sub.mkdir(parents=True)
        (parent_repo / ".git").mkdir()
        (parent_repo / ".git/HEAD").write_text("ref: refs/heads/main\n")
        (home / "ctx-calls.log").unlink(missing_ok=True)
        write_tool(ctx_bin / "velm-context",
                   'printf x >> "$HOME/ctx-calls.log"\n'
                   'if [ -f ../../.nvmrc ]; then printf "normal\\tnode %s\\n" "$(cat ../../.nvmrc)"; else printf "normal\\t\\n"; fi\n')
        parent_out = run_zsh(
            'cd "$HOME/parent-repo/apps/api"; source "$TE_ROOT/dot_config/zsh/conf.d/90-prompt.zsh"; '
            'set_poshcontext; set_poshcontext; '
            'c1=$(wc -c < "$HOME/ctx-calls.log" | tr -d " "); '
            'printf "20\\n" > "$HOME/parent-repo/.nvmrc"; set_poshcontext; '
            'c2=$(wc -c < "$HOME/ctx-calls.log" | tr -d " "); '
            'print -r -- "${c1}|${c2}|${VELM_PROJECT_CONTEXT}"',
            env,
        ).strip()
        assert parent_out == "1|2|node 20", parent_out

        write_tool(bin_dir / "gpg-connect-agent", 'printf "%s" "$GPG_TTY" > "$HOME/agent-tty"\n'
                   'while [ ! -e "$HOME/release-agent" ]; do sleep 0.05; done\n'
                   ': > "$HOME/agent-finished"\n')
        master, slave = pty.openpty()
        try:
            # The fake agent cannot finish until AFTER the shell returns.
            process = subprocess.Popen([ZSH, "-dfc", 'source "$TE_ROOT/dot_config/zsh/conf.d/80-gpg.zsh"'],
                                       env=env, stdin=slave, stdout=slave, stderr=slave)
            assert process.wait(timeout=3) == 0
            deadline = time.monotonic() + 3
            while not (home / "agent-tty").exists() and time.monotonic() < deadline:
                time.sleep(0.02)
            assert (home / "agent-tty").read_text().startswith("/dev/"), "GPG_TTY was not propagated"
        finally:
            (home / "release-agent").touch()
            os.close(slave)
            os.close(master)
        deadline = time.monotonic() + 3
        while not (home / "agent-finished").exists() and time.monotonic() < deadline:
            time.sleep(0.02)
        assert (home / "agent-finished").exists(), "detached agent did not finish"

print("startup behavior: PASS" if ZSH else "startup behavior: SKIP (Zsh unavailable)")
