#!/bin/env bash

# Send the build document to Telegram with the newest changelog entry.
set -uo pipefail

file="$1"
workspace="${GITHUB_WORKSPACE:-$PWD}"
thumbnail="$workspace/logo.jpg"

if [ ! -f "$file" ]; then
	echo "error: File not found" >&2
	exit 1
fi

if [ -z "${BOT_TOKEN:-}" ] || [ -z "${CHAT_ID:-}" ]; then
	echo "error: BOT_TOKEN or CHAT_ID is not set" >&2
	exit 1
fi

escape_html() {
	sed -e 's/&/\&amp;/g' -e 's/</\&lt;/g' -e 's/>/\&gt;/g'
}

# Newest "## AZenith ..." section of changelog.md, without its heading.
changelog=""
changelog_file="$workspace/changelog.md"
if [ -f "$changelog_file" ]; then
	changelog=$(awk '
		/^## / { if (found) exit; found = 1 }
		found { print }
	' "$changelog_file" | sed -e '/^## /d' -e '/^### .*Changelog/d' -e 's/[[:space:]]*$//')
	# Trim leading/trailing blank lines and collapse runs of blank lines.
	changelog=$(printf '%s\n' "$changelog" | awk 'NF { blank = 0; print; next } { if (!blank++) print }')
fi

# Keep the whole caption under Telegram's 1024-character limit.
budget=600
trimmed=""
if [ -n "$changelog" ]; then
	while IFS= read -r line; do
		candidate="$trimmed"
		if [ -n "$candidate" ]; then
			candidate+=$'\n'
		fi
		candidate+="$line"
		if [ "${#candidate}" -gt "$budget" ]; then
			if [ -z "$trimmed" ]; then
				trimmed="${line:0:$((budget - 20))}…"
			else
				trimmed+=$'\n… (truncated)'
			fi
			break
		fi
		trimmed="$candidate"
	done <<<"$changelog"
	changelog="$trimmed"
fi

build_version=""
if [ -f "$workspace/version" ]; then
	build_version=$(tr -d '\n\r ' <"$workspace/version")
fi

module_name=""
if [ -f "$workspace/module.yaml" ]; then
	module_name=$(sed -n 's/^name:[[:space:]]*//p' "$workspace/module.yaml" | head -n1)
fi

title="${module_name:-${TITLE:-Stellarium}}"
if [ -n "$build_version" ]; then
	title+=" $build_version"
fi

caption="<b>$(printf '%s' "$title" | escape_html)</b>
#ci_${VERSION:-unknown}"

if [ -n "$changelog" ]; then
	caption+=$'\n\n<b>Changelog</b>\n'
	caption+=$(printf '%s' "$changelog" | escape_html)
fi

if [ -n "${COMMIT_MESSAGE:-}" ]; then
	caption+=$'\n\n<pre>'
	caption+=$(printf '%s' "$COMMIT_MESSAGE" | escape_html)
	caption+='</pre>'
fi

# Link the exact commit first, then the workflow run on the next line.
commit_sha="${GITHUB_SHA:-}"
commit_url="${COMMIT_URL:-}"
if [ -n "${GITHUB_EVENT_PATH:-}" ] && [ -f "$GITHUB_EVENT_PATH" ] && command -v python3 >/dev/null 2>&1; then
	event_sha=$(python3 -c '
import json, os
with open(os.environ["GITHUB_EVENT_PATH"], encoding="utf-8") as fh:
    data = json.load(fh)
pr = data.get("pull_request") or {}
sha = (pr.get("head") or {}).get("sha")
if not sha:
    sha = data.get("after") or (data.get("head_commit") or {}).get("id") or ""
print(sha)
')
	if [ -n "$event_sha" ]; then
		commit_sha="$event_sha"
	fi
fi
if [ -z "$commit_url" ] && [ -n "$commit_sha" ] && [ -n "${GITHUB_REPOSITORY:-}" ]; then
	commit_url="${GITHUB_SERVER_URL:-https://github.com}/${GITHUB_REPOSITORY}/commit/${commit_sha}"
fi

links=""
if [ -n "$commit_url" ]; then
	commit_label="${commit_sha:0:7}"
	[ -n "$commit_label" ] || commit_label="Commit"
	links+="Commit: <a href=\"$commit_url\">$commit_label</a>"
fi
if [ -n "${RUN_URL:-}" ]; then
	if [ -n "$links" ]; then
		links+=$'\n'
	fi
	links+="Workflow run: <a href=\"$RUN_URL\">$RUN_URL</a>"
fi
if [ -n "$links" ]; then
	caption+=$'\n\n'
	caption+="$links"
fi

response=$(curl -sS "https://api.telegram.org/bot${BOT_TOKEN}/sendDocument" \
	-F document=@"$file" \
	-F chat_id="$CHAT_ID" \
	-F "disable_web_page_preview=true" \
	-F "parse_mode=HTML" \
	-F thumb=@"$thumbnail" \
	--form-string "caption=$caption")

echo "$response"

if ! printf '%s' "$response" | grep -q '"ok":true'; then
	echo "error: Telegram rejected the upload" >&2
	exit 1
fi
