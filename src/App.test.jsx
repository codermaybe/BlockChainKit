import { fireEvent, render, screen } from '@testing-library/react';
import App from './App.jsx';
import { I18nProvider } from './lib/i18n.jsx';
import { ThemeProvider } from './lib/theme.jsx';
import { AppSettingsProvider } from './state/AppSettingsContext.jsx';

test('renders app shell', async () => {
  localStorage.removeItem('chainkit-active-tool');
  render(
    <I18nProvider>
      <ThemeProvider>
        <AppSettingsProvider>
          <App />
        </AppSettingsProvider>
      </ThemeProvider>
    </I18nProvider>
  );
  expect(screen.getByText(/BlockchainKit/i)).toBeInTheDocument();
  expect(screen.getAllByRole('heading', { level: 1 })).toHaveLength(1);
  const sidebar = screen.getByRole('navigation', { name: 'Main' });
  const codec = [...sidebar.querySelectorAll('button')].find((button) => /编码与哈希|Encoding & Hashing/.test(button.textContent));
  expect(codec).toBeTruthy();
  fireEvent.click(codec);
  expect(await screen.findByRole('heading', { name: /编码与哈希|Encoding & Hashing/ })).toBeInTheDocument();
  fireEvent.click(await screen.findByRole('tab', { name: /ABI/ }));
  expect(await screen.findByText('Encode')).toBeInTheDocument();
  expect(await screen.findByText('Decode')).toBeInTheDocument();
});
