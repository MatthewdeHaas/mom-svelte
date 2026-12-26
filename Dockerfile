# Multi-stage SvelteKit production build (Node 26 LTS).
# Placeholder auth env vars satisfy SSR build-time checks; real values are injected at runtime in Railway.


# ---------- Builder ----------
FROM node:26-alpine AS base
WORKDIR /app
# Node 25+ no longer ships Corepack, so install pnpm directly. Build stage only:
# pnpm is not present in the runtime stage.
RUN npm install -g pnpm@10

FROM base AS deps
COPY package.json pnpm-lock.yaml ./
RUN pnpm install --frozen-lockfile --ignore-scripts

FROM deps AS builder
COPY . .
ARG BETTER_AUTH_SECRET=build-time-placeholder
ARG BETTER_AUTH_URL=http://localhost:3000
ENV BETTER_AUTH_URL=$BETTER_AUTH_URL
ENV BETTER_AUTH_SECRET=$BETTER_AUTH_SECRET
RUN pnpm run build

FROM deps AS prod-deps
RUN pnpm prune --prod --ignore-scripts


# ---------- Runtime ----------
FROM node:26-alpine AS runtime
WORKDIR /app
ENV NODE_ENV=production
COPY --from=builder /app/build ./build
COPY --from=builder /app/package.json ./package.json
COPY --from=prod-deps /app/node_modules ./node_modules

EXPOSE 3000
# Seeding is NOT run at container start. Run it as an explicit one-off
# against the target DB (see docs/ops.md): `pnpm seed:admin` from a dev shell.
CMD ["node", "build"]
