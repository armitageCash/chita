import { createRouter, createWebHistory } from 'vue-router'
import OverviewView from '@/views/OverviewView.vue'
import CodeView from '@/views/CodeView.vue'
import CommitsView from '@/views/CommitsView.vue'
import CommitDetailsView from '@/views/CommitDetailsView.vue'
import BranchesView from '@/views/BranchesView.vue'
import ActivityView from '@/views/ActivityView.vue'
import NodesView from '@/views/NodesView.vue'
import PullRequestsView from '@/views/PullRequestsView.vue'
import PullRequestDetailView from '@/views/PullRequestDetailView.vue'
import IssuesView from '@/views/IssuesView.vue'
import IssueDetailView from '@/views/IssueDetailView.vue'
import ActionsView from '@/views/ActionsView.vue'
import WorkspaceView from '@/views/WorkspaceView.vue'
import SettingsView from '@/views/SettingsView.vue'
import TagsView from '@/views/TagsView.vue'
import ReleasesView from '@/views/ReleasesView.vue'
import ArtifactsView from '@/views/ArtifactsView.vue'
import MarketplaceView from '@/views/MarketplaceView.vue'

const router = createRouter({
  history: createWebHistory(),
  routes: [
    { path: '/', component: OverviewView, meta: { title: 'Resumen' } },
    { path: '/workspace', component: WorkspaceView, meta: { title: 'Repositorios' } },
    { path: '/code', component: CodeView, meta: { title: 'Archivos' } },
    { path: '/commits', component: CommitsView, meta: { title: 'Commits' } },
    { path: '/commits/:id', component: CommitDetailsView, meta: { title: 'Detalle del commit' } },
    { path: '/branches', component: BranchesView, meta: { title: 'Ramas' } },
    { path: '/activity', component: ActivityView, meta: { title: 'Actividad' } },
    { path: '/nodes', component: NodesView, meta: { title: 'Nodos conectados' } },
    {
      path: '/pull-requests',
      component: PullRequestsView,
      meta: { title: 'Pull requests' },
    },
    {
      path: '/pull-requests/:id',
      component: PullRequestDetailView,
      meta: { title: 'Pull request' },
    },
    {
      path: '/issues',
      component: IssuesView,
      meta: { title: 'Issues' },
    },
    {
      path: '/issues/:id',
      component: IssueDetailView,
      meta: { title: 'Issue' },
    },
    {
      path: '/actions',
      component: ActionsView,
      meta: { title: 'Actions' },
    },
    {
      path: '/settings',
      component: SettingsView,
      meta: { title: 'Configuración' },
    },
    {
      path: '/pipelines',
      redirect: '/actions',
    },
    { path: '/releases', component: ReleasesView, meta: { title: 'Releases' } },
    { path: '/tags', component: TagsView, meta: { title: 'Tags' } },
    { path: '/artifacts', component: ArtifactsView, meta: { title: 'Artefactos' } },
    { path: '/marketplace', component: MarketplaceView, meta: { title: 'Marketplace' } },
  ],
})

export default router
