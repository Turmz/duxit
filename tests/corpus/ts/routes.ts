import type { Routes } from '@angular/router';
import { authGuard } from './auth.guard';

export const routes: Routes = [
  { path: '', loadComponent: () => import('./home/home.component').then((m) => m.HomeComponent) },
  {
    path: 'orders',
    canActivate: [authGuard],
    loadChildren: () => import('./orders/orders.routes').then((m) => m.ORDER_ROUTES),
  },
  { path: '**', redirectTo: '' },
];
