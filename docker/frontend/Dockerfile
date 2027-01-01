# Build SPA (Vite); JS/CSS live under frontend/static (Vite alias @static).
FROM node:22-bookworm AS build
ARG MARREQ_VERSION=
ARG MARREQ_GIT_SHA=unknown
# Defaults to the UTC time at which the build layer runs.
ARG MARREQ_BUILD_DATE=
ENV MARREQ_GIT_SHA=${MARREQ_GIT_SHA}
ENV MARREQ_VERSION=${MARREQ_VERSION}
WORKDIR /build/frontend
# Install exactly what the lockfile pins (same as CI); a lockfile-less
# `npm install` re-resolves every build and hit an npm 10 resolver crash.
COPY frontend/package.json frontend/package-lock.json ./
RUN npm ci --no-audit --no-fund
COPY frontend/ ./
RUN MARREQ_BUILD_DATE="${MARREQ_BUILD_DATE:-$(date -u +%Y-%m-%dT%H:%M:%SZ)}" npm run build

FROM nginx:alpine
ARG MARREQ_VERSION=
ARG MARREQ_GIT_SHA=unknown
LABEL org.opencontainers.image.title="marreq-frontend" \
      org.opencontainers.image.source="https://github.com/MarreqSW/Marreq" \
      org.opencontainers.image.version="${MARREQ_VERSION:-dev}" \
      org.opencontainers.image.revision="${MARREQ_GIT_SHA}"
# Only substitute MARREQ_* in templates — avoids envsubst touching unrelated nginx `$vars`.
ENV NGINX_ENVSUBST_FILTER=^MARREQ_
ENV MARREQ_BACKEND_HOST=marreq-server
ENV MARREQ_BACKEND_PORT=8000
ENV MARREQ_MCP_HOST=mcp-server
ENV MARREQ_MCP_PORT=3000
# Outer reverse proxies whose X-Forwarded-For is trusted; empty = none.
ENV MARREQ_TRUSTED_PROXIES=
# Optional usage statistics with a self-hosted Umami (issue #412); empty = off.
ENV MARREQ_UMAMI_WEBSITE_ID=
ENV MARREQ_UMAMI_HOST=umami
ENV MARREQ_UMAMI_PORT=3000
COPY --from=build /build/frontend/dist /usr/share/nginx/html
COPY docker/frontend/nginx.conf.template /etc/nginx/templates/default.conf.template
COPY --chmod=755 docker/frontend/30-marreq-real-ip.sh /docker-entrypoint.d/30-marreq-real-ip.sh
COPY --chmod=755 docker/frontend/40-marreq-umami.sh /docker-entrypoint.d/40-marreq-umami.sh
EXPOSE 80
